//! Plugin actions: capture at the keypress, admit, validate and launch off the input loop, and report one attributed
//! outcome at session scope. A background action's worker starts the program itself; a terminal action's worker hands
//! it to the input loop, which alone may lend the terminal, and waits for how it ended.
//!
//! The request is the selection of the snapshot the person saw, captured once; navigation afterwards never
//! retargets it. A worker checks the plugin directory and the captured selection against disk, hands the request to
//! the plugin program exactly once under its own trace root, and reports what happened. A plugin's reply, argument
//! vector, request, and output are data: none of them reaches a notice, a history entry, a span, or a diagnostic.

use std::ffi::OsString;
use std::sync::mpsc;

use serde_json::{Value, json};

use super::history::{self, Cause, Failure};
use super::plugin_manifest::{Mode, Scope};
use super::plugins::{PluginRegistry, PluginSource, Recheck, RestartReason};
use super::programs::{self, NonInteractive, exchange_reason, restart_reason};
use super::selection::{self, Captured, Refusal};
use super::text::safe;
use super::work::{self, Handoff, Launch, Outcome, SESSION, WorkKind, WorkerPorts};
use super::{Focus, Notice, PluginHandle, Session, Severity, Work};
use crate::files::ReadFiles;
use crate::programs::{Outcome as Exchange, RunPrograms};
use crate::trace::{
    self, CommandTracer, PLUGIN_ACTION_ATTRIBUTE, PLUGIN_ATTRIBUTE, PLUGIN_OUTCOME_ATTRIBUTE,
    PLUGIN_SCOPE_ATTRIBUTE, roots,
};

/// The operation under the action's root that carries its host-assigned identities and the kind of its outcome.
const OPERATION: &str = "plugin action";

const BUSY: &str = "Wait for the current workspace operation to finish";

/// Why an action with `requires` was not started: no observation of the selection gave it a target.
pub(crate) const NEEDS_TARGET: &str =
    "Action needs a current, fully visible observation with a target";

/// How long a plugin action's notice stays.
const NOTICE: std::time::Duration = std::time::Duration::from_secs(5);

/// How a plugin action ended.
#[derive(Debug)]
pub(crate) enum Ended {
    Succeeded,
    Revoked,
    /// The dashboard quit, or the session was interrupted, before the program ended.
    Cancelled,
    /// The plugin directory is no longer where it was registered.
    Restart(RestartReason),
    /// The selection no longer reads as it did when it was captured.
    Refused(Refusal),
    /// The program was not started, or did not exit 0 within its bounds.
    Failed(Exchange),
}

impl Ended {
    /// The kind of ending, as a span records it: a name, never a value.
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Cancelled => "cancelled",
            Self::Restart(_) => "restart",
            Self::Revoked | Self::Refused(_) => "stale",
            Self::Failed(_) => "failed",
        }
    }

    /// The outcome as a notice states it for the action titled `title`.
    pub(crate) fn summary(&self, title: &str) -> String {
        match self {
            Self::Succeeded => format!("{} succeeded", safe(title)),
            Self::Cancelled => format!("{} was cancelled before it ended", safe(title)),
            failed => format!("{} failed: {}", safe(title), failed.reason()),
        }
    }

    /// Why it did not succeed, without a path, name, argument, or output of anything selected or run.
    pub(crate) fn reason(&self) -> String {
        match self {
            Self::Succeeded => "succeeded".to_owned(),
            Self::Cancelled => "was cancelled before it ended".to_owned(),
            Self::Restart(reason) => restart_reason(*reason),
            Self::Revoked => {
                "observation changed or lost visibility; show it in full and try again".into()
            }
            Self::Refused(refusal) => format!("the selection is stale: {}", refused(refusal)),
            Self::Failed(outcome) => exchange_reason(*outcome),
        }
    }
}

fn refused(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::Missing { .. } => "its target is missing",
        Refusal::Unreadable { .. } => "its target could not be read",
        Refusal::Changed { .. } => "it changed since it was selected",
        Refusal::IncompleteInventory { .. } => "its worktrees could not all be read",
        Refusal::Unavailable { .. } => "a value of it cannot be given without loss",
    }
}

/// What a finished action reports: who ran what, and how it ended.
#[derive(Debug)]
pub(crate) struct Report {
    plugin: String,
    title: String,
    ended: Ended,
}

/// Everything a worker is handed, captured at the keypress.
struct Job {
    mode: Mode,
    permission: Option<super::observers::Permission>,
    plugin: String,
    action: String,
    title: String,
    scope: Scope,
    source: PluginSource,
    registry: PluginRegistry,
    argv: Vec<String>,
    request: Vec<u8>,
    captured: Captured,
}

/// Answers the key of plugin action `handle` pressed in `focus`, over the snapshot the screen showed.
pub(super) fn start(
    session: &mut Session<'_>,
    work: &mut Work<'_, '_>,
    handle: PluginHandle,
    focus: &Focus,
    screen: &mut dyn super::Screen,
) {
    let Some(entry) = session.plugin_bindings.actions.get(handle).cloned() else {
        return;
    };
    if entry.requires.is_some() && !entry.dependency_valid {
        return;
    }
    let Some(scope) = selection::resolve_scope(&entry.scopes, &focus.scopes) else {
        return;
    };
    if session.busy(work) {
        notify(session, Severity::Warning, &entry.plugin, BUSY.to_owned());
        return;
    }
    let report = |ended| Report {
        plugin: entry.plugin.clone(),
        title: entry.title.clone(),
        ended,
    };
    let Some(snapshot) = screen.snapshot() else {
        finish(
            report(Ended::Refused(Refusal::Unavailable {
                what: "the selection".into(),
            })),
            session,
        );
        return;
    };
    let environment = match &focus.identity {
        selection::FocusIdentity::Environment { environment }
        | selection::FocusIdentity::Worktree { environment, .. } => snapshot
            .environments
            .iter()
            .find(|read| read.name == *environment),
        _ => None,
    };
    let context = match selection::project(snapshot.workspace, environment, &focus.identity, scope)
    {
        Ok(context) => context,
        Err(refusal) => {
            finish(report(Ended::Refused(refusal)), session);
            return;
        }
    };
    let Some(source) = session
        .plugins
        .sources()
        .iter()
        .find(|source| source.is_enabled() && source.id.as_deref() == Some(entry.plugin.as_str()))
        .cloned()
    else {
        return;
    };
    let mut request = request_json(&context, &entry.action);
    let permission = if let Some(observer) = &entry.requires {
        let Some((permission, target)) = screen.observers().and_then(|observations| {
            observations.permission(&entry.plugin, observer, &context.selection)
        }) else {
            notify(
                session,
                Severity::Warning,
                &entry.plugin,
                NEEDS_TARGET.into(),
            );
            return;
        };
        request["target"] = Value::Object(target.object().clone());
        Some(permission)
    } else {
        None
    };
    let mut job = Job {
        mode: entry.mode,
        permission,
        plugin: entry.plugin.clone(),
        action: entry.action.clone(),
        title: entry.title.clone(),
        scope,
        source,
        registry: session.plugins.clone(),
        argv: entry.command.argv().to_vec(),
        request: request.to_string().into_bytes(),
        captured: Captured {
            focus: focus.identity.clone(),
            scope,
            context,
        },
    };
    let ready = work.ready();
    let started = work.start_action(roots::PLUGIN_ACTION, move |ports, _| {
        Outcome::PluginAction(Box::new(run(ports, &mut job, &ready)))
    });
    if !started {
        notify(session, Severity::Warning, &entry.plugin, BUSY.to_owned());
    }
}

/// The worker's body: validate against disk, launch once, and say how it ended.
fn run(ports: &WorkerPorts<'_>, job: &mut Job, ready: &mpsc::Sender<Handoff>) -> Report {
    let (plugin, action, scope) = (job.plugin.clone(), job.action.clone(), job.scope);
    let ended = traced(ports.tracer, &plugin, &action, scope, |context| {
        dispatch(ports, job, ready, context)
    });
    Report {
        plugin: job.plugin.clone(),
        title: job.title.clone(),
        ended,
    }
}

/// Runs `body` under the action's operation span, handing it the trace context its program continues, and records
/// the kind of its ending.
pub(crate) fn traced(
    tracer: &dyn CommandTracer,
    plugin: &str,
    action: &str,
    scope: Scope,
    body: impl FnOnce(Option<(String, Option<String>)>) -> Ended,
) -> Ended {
    let mut span = tracer.operation(
        OPERATION,
        &[
            (PLUGIN_ATTRIBUTE, plugin),
            (PLUGIN_ACTION_ATTRIBUTE, action),
            (PLUGIN_SCOPE_ATTRIBUTE, scope.name()),
        ],
    );
    let ended = body(span.child_context());
    span.set_attribute(PLUGIN_OUTCOME_ATTRIBUTE, ended.kind());
    if !matches!(ended, Ended::Succeeded) {
        span.failed(ended.kind());
    }
    ended
}

/// Confirms, just before a launch, that `source` is where `registry` found it and that `captured` still reads as
/// it did.
pub(crate) fn confirm(
    ports: &ConfirmPorts<'_>,
    registry: &PluginRegistry,
    source: &PluginSource,
    captured: &Captured,
) -> Result<(), Ended> {
    if let Recheck::Restart(reason) = registry.recheck(ports.files, source) {
        return Err(Ended::Restart(reason));
    }
    selection::confirm(
        ports.files,
        ports.programs,
        ports.tracer,
        ports.start,
        captured,
        ports.program,
    )
    .map_err(Ended::Refused)
}

/// What the pre-launch check reads through.
pub(crate) struct ConfirmPorts<'p> {
    pub files: &'p dyn ReadFiles,
    /// Already non-interactive.
    pub programs: &'p dyn RunPrograms,
    pub tracer: &'p dyn CommandTracer,
    pub start: &'p std::path::Path,
    pub program: &'static str,
}

/// How a terminal action ended, from what its launch answered; `None` when it was never answered.
pub(crate) fn terminal_ended(outcome: Option<Exchange>) -> Ended {
    match outcome {
        Some(Exchange::Success) => Ended::Succeeded,
        Some(Exchange::Cancelled) | None => Ended::Cancelled,
        Some(other) => Ended::Failed(other),
    }
}

/// How a background action ended, from its exchange's outcome.
pub(crate) fn background_ended(outcome: Exchange) -> Ended {
    match outcome {
        Exchange::Success => Ended::Succeeded,
        Exchange::Cancelled => Ended::Cancelled,
        other => Ended::Failed(other),
    }
}

fn dispatch(
    ports: &WorkerPorts<'_>,
    job: &mut Job,
    ready: &mpsc::Sender<Handoff>,
    context: Option<(String, Option<String>)>,
) -> Ended {
    let programs = NonInteractive(ports.programs);
    let checks = ConfirmPorts {
        files: ports.files,
        programs: &programs,
        tracer: ports.tracer,
        start: ports.start,
        program: ports.program,
    };
    let confirm = || confirm(&checks, &job.registry, &job.source, &job.captured);
    if let Err(ended) = confirm() {
        return ended;
    }
    if let Some(permission) = job.permission.take() {
        // Bracket consumption with native identity checks. A checkout during
        // the UI round trip need not have caused a dashboard refresh. Keep
        // the immutable request here until both checks agree; never re-observe.
        match work::hand_over(
            ready,
            |reply| Handoff::Authorize { permission, reply },
            ports.cancelled,
        ) {
            Some(true) => {}
            Some(false) => return Ended::Revoked,
            None => return Ended::Cancelled,
        }
        if let Err(ended) = confirm() {
            return ended;
        }
    }
    if job.mode == Mode::Terminal {
        let mut env: Vec<(OsString, OsString)> = Vec::new();
        let mut remove: Vec<OsString> = Vec::new();
        trace::lay_context(context, &mut env, &mut remove);
        let launch = Launch {
            args: job.argv.iter().map(OsString::from).collect(),
            cwd: job.source.directory.clone(),
            env,
            remove,
            request: std::mem::take(&mut job.request),
        };
        return terminal_ended(work::hand_over(
            ready,
            |reply| Handoff::Terminal { launch, reply },
            ports.cancelled,
        ));
    }
    let exchanged = programs::background(
        &programs,
        &job.argv,
        &job.source.directory,
        &job.request,
        context,
        ports.cancelled,
    );
    background_ended(exchanged.outcome)
}

/// The request an action's program reads: the captured context, marked as a call of the action `action`.
pub(crate) fn request_json(context: &selection::Context, action: &str) -> Value {
    let mut request = context.to_json();
    request["kind"] = json!("action");
    request["id"] = json!(action);
    request
}

/// Reports a finished action at session scope: a notice naming the plugin and action, and for a failure a history
/// entry with the typed reason. Focus is never moved.
pub(super) fn finish(report: Report, session: &mut Session<'_>) {
    let Report {
        plugin,
        title,
        ended,
    } = report;
    let text = ended.summary(&title);
    let severity = match &ended {
        Ended::Succeeded => Severity::Information,
        Ended::Cancelled => Severity::Warning,
        failed => {
            let location = format!("Plugin {}: {}", safe(&plugin), safe(&title));
            history::record_notified(
                session,
                Failure {
                    location,
                    repository: None,
                    cause: Cause::Other(failed.reason()),
                    title: "plugin error",
                },
            );
            Severity::Error
        }
    };
    notify(session, severity, &plugin, text);
}

fn notify(session: &mut Session<'_>, severity: Severity, plugin: &str, text: String) {
    let now = session.clock.monotonic();
    session.notices.notify(
        now,
        Notice {
            hidden_on: None,
            batch: None,
            severity,
            title: Some(safe(plugin).into_owned()),
            text,
        },
        NOTICE,
    );
}

/// Whether `ticket` is the session-scoped completion of an action.
pub(super) fn is_action(ticket: &super::work::Ticket) -> bool {
    ticket.screen == SESSION && ticket.kind == WorkKind::PluginAction
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::{Exit, Refusal as Declined};
    use crate::topics::dashboard_plugin_example;

    #[test]
    fn the_dashboard_topic_example_request_is_the_one_a_standalone_action_is_sent() {
        let context = selection::Context {
            workspace: selection::WorkspaceInfo {
                root: "/home/me/work/winter".into(),
                main_branch: "main".into(),
            },
            selection: selection::Selection::Standalone(selection::Repository {
                name: "docs".into(),
                path: "/home/me/work/winter/docs".into(),
                main_branch: Some("main".into()),
            }),
        };
        let documented: Value = serde_json::from_str(dashboard_plugin_example("json")).unwrap();
        assert_eq!(documented, request_json(&context, "open"));
    }

    fn endings() -> Vec<Ended> {
        vec![
            Ended::Succeeded,
            Ended::Revoked,
            Ended::Cancelled,
            Ended::Restart(RestartReason::Moved),
            Ended::Refused(Refusal::Missing {
                target: "/private/target".into(),
            }),
            Ended::Refused(Refusal::Changed {
                what: "/private/path".into(),
            }),
            Ended::Failed(Exchange::Exit(Exit::Code(3))),
            Ended::Failed(Exchange::Exit(Exit::Signal(9))),
            Ended::Failed(Exchange::Deadline),
            Ended::Failed(Exchange::Limit),
            Ended::Failed(Exchange::IncompleteInput),
            Ended::Failed(Exchange::Refused(Declined::Unsupported)),
            Ended::Failed(Exchange::LaunchError(std::io::ErrorKind::NotFound)),
        ]
    }

    #[test]
    fn every_ending_has_its_own_reason_and_none_carries_a_target() {
        let reasons: Vec<String> = endings().iter().map(Ended::reason).collect();
        for (at, reason) in reasons.iter().enumerate() {
            assert!(
                !reasons[at + 1..].contains(reason),
                "{reason} is not distinct"
            );
            assert!(!reason.contains("/private"), "{reason}");
        }
    }
}
