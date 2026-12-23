//! One observation or action of an enabled plugin, run from the command line against subjects it names, through
//! the dashboard's own pieces: the registry it resolves at launch, its request encoding, its program exchange and
//! bounds, its reply decoding, and its action checks and outcomes.
//!
//! A subject is named in the dashboard's terms: `workspace`, a standalone's name, an environment's name, or
//! `<env>/<repo>` for a worktree. A refusal names no command, and a target's values are shown only when asked.

use std::ffi::OsString;

use serde_json::{Map, Value, json};

use super::{PluginAction, PluginObservation, PluginRegistry, PluginSource};
use crate::config_model::Workspace as Loaded;
pub(crate) use crate::dashboard::action::Ended;
use crate::dashboard::action::{
    self, ConfirmPorts, NEEDS_TARGET, background_ended, request_json, terminal_ended,
};
use crate::dashboard::collect::Environment as EnvironmentRead;
use crate::dashboard::detail::TableTarget;
use crate::dashboard::observation::{self, Batch, ItemOutcome, Plan, Subject, Target};
use crate::dashboard::observers::ChunkError;
use crate::dashboard::observers::chunk::{self, Ports as ChunkPorts};
use crate::dashboard::plugin_manifest::{Mode, Scope};
use crate::dashboard::programs::{self, NonInteractive};
use crate::dashboard::selection::{
    self, Captured, FocusIdentity, Refusal, Selection, Snapshot, WorkspaceInfo,
};
use crate::dashboard::terminal::{OpenError, OpenTerminal};
use crate::files::ReadFiles;
use crate::process::Interrupts;
use crate::programs::{Exchanged, RunPrograms};
use crate::trace::{self, CommandTracer};

/// A subject named on the command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Named {
    Workspace,
    Environment(String),
    Worktree {
        environment: String,
        repository: String,
    },
    Standalone(String),
}

impl Named {
    /// `workspace`, `<env>/<repo>`, or a name: a standalone's when the configuration declares one by it,
    /// otherwise an environment's.
    pub(crate) fn parse(workspace: &Loaded, text: &str) -> Self {
        if text == "workspace" {
            return Self::Workspace;
        }
        if let Some((environment, repository)) = text.split_once('/') {
            return Self::Worktree {
                environment: environment.to_owned(),
                repository: repository.to_owned(),
            };
        }
        let standalone = workspace
            .config
            .standalone_repositories
            .iter()
            .any(|entry| entry.common.name == text);
        if standalone {
            Self::Standalone(text.to_owned())
        } else {
            Self::Environment(text.to_owned())
        }
    }

    pub(crate) fn scope(&self) -> Scope {
        match self {
            Self::Workspace => Scope::Workspace,
            Self::Environment(_) => Scope::Environment,
            Self::Worktree { .. } => Scope::Worktree,
            Self::Standalone(_) => Scope::Standalone,
        }
    }

    fn focus(&self) -> FocusIdentity {
        match self {
            Self::Workspace => FocusIdentity::Workspace,
            Self::Environment(environment) => FocusIdentity::Environment {
                environment: environment.clone(),
            },
            Self::Worktree {
                environment,
                repository,
            } => FocusIdentity::Worktree {
                environment: environment.clone(),
                repository: repository.clone(),
            },
            Self::Standalone(name) => FocusIdentity::Table {
                name: name.clone(),
                kind: TableTarget::Standalone,
            },
        }
    }

    fn environment(&self) -> Option<&str> {
        match self {
            Self::Environment(environment) | Self::Worktree { environment, .. } => {
                Some(environment)
            }
            Self::Workspace | Self::Standalone(_) => None,
        }
    }
}

impl std::fmt::Display for Named {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Workspace => f.write_str("workspace"),
            Self::Environment(name) | Self::Standalone(name) => f.write_str(name),
            Self::Worktree {
                environment,
                repository,
            } => write!(f, "{environment}/{repository}"),
        }
    }
}

/// The subject a decoded item answers, named as on the command line.
pub(crate) fn subject_name(subject: &Subject) -> String {
    match subject {
        Subject::Environment(environment) => environment.name.clone(),
        Subject::Worktree {
            environment,
            repository,
            ..
        } => format!("{environment}/{}", repository.repository.name),
    }
}

/// Why nothing was run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginRefusal {
    #[error("{0} is not of the form <plugin>/<id>")]
    Name(String),
    #[error("no plugin declaration has the id {0}")]
    Unknown(String),
    /// A declaration was found and is not enabled; the label and reason are the inventory's.
    #[error("plugin {id} is {label}: {reason}")]
    NotEnabled {
        id: String,
        label: &'static str,
        reason: String,
    },
    #[error("plugin {plugin} declares no {kind} {id}")]
    NoContribution {
        plugin: String,
        kind: &'static str,
        id: String,
    },
    #[error("{subject} has the {scope} scope; {kind} {name} applies to {scopes}")]
    Scope {
        subject: String,
        scope: &'static str,
        kind: &'static str,
        name: String,
        scopes: String,
    },
    #[error(
        "action {0} requires observation {1}, which is missing or does not cover every scope; the dashboard leaves it unbound"
    )]
    Requirement(String, String),
    #[error("{subject}: {refusal}")]
    Selection { subject: String, refusal: Refusal },
    #[error("the request cannot name the workspace: {0}")]
    Workspace(Refusal),
    #[error(
        "{subject}: {environment} is not an environment the dashboard lists: an alias or a recorded environment whose directory holds a project worktree"
    )]
    NotEnvironment {
        subject: String,
        environment: String,
    },
    #[error("{subject}: the environments of the workspace cannot be read: {reason}")]
    Environments { subject: String, reason: String },
}

/// Refuses each subject whose environment is not one the dashboard lists: an alias or a name of the state
/// registry whose directory holds a project worktree, as its environment collection yields them.
fn listed_environments(
    workspace: &Loaded,
    files: &dyn ReadFiles,
    named: &[Named],
) -> Result<(), PluginRefusal> {
    let Some(first) = named.iter().find(|subject| subject.environment().is_some()) else {
        return Ok(());
    };
    let registry =
        crate::state_registry::read_in_order(files, &workspace.root).map_err(|error| {
            PluginRefusal::Environments {
                subject: first.to_string(),
                reason: error.to_string(),
            }
        })?;
    let listed: Vec<String> =
        crate::environments::candidates(files, &workspace.root, &workspace.config, &registry)
            .into_iter()
            .filter(|candidate| !matches!(candidate.listed, Ok(false)))
            .map(|candidate| candidate.name)
            .collect();
    for subject in named {
        if let Some(environment) = subject.environment()
            && !listed.iter().any(|name| name == environment)
        {
            return Err(PluginRefusal::NotEnvironment {
                subject: subject.to_string(),
                environment: environment.to_owned(),
            });
        }
    }
    Ok(())
}

/// The enabled source whose id is `plugin`, or the inventory's reason none is.
pub(crate) fn enabled<'r>(
    registry: &'r PluginRegistry,
    plugin: &str,
) -> Result<&'r PluginSource, PluginRefusal> {
    let claims = || {
        registry
            .sources()
            .iter()
            .filter(|source| source.id.as_deref() == Some(plugin))
    };
    if let Some(source) = claims().find(|source| source.is_enabled()) {
        return Ok(source);
    }
    let source = claims()
        .next()
        .ok_or_else(|| PluginRefusal::Unknown(plugin.to_owned()))?;
    Err(PluginRefusal::NotEnabled {
        id: plugin.to_owned(),
        label: source.state.label(),
        reason: source.state.reason().unwrap_or_default(),
    })
}

/// `<plugin>/<id>` split at its one slash.
pub(crate) fn split(name: &str) -> Result<(&str, &str), PluginRefusal> {
    match name.split_once('/') {
        Some((plugin, id)) if !plugin.is_empty() && !id.is_empty() && !id.contains('/') => {
            Ok((plugin, id))
        }
        _ => Err(PluginRefusal::Name(name.to_owned())),
    }
}

fn scope_names(scopes: &[Scope]) -> String {
    scopes
        .iter()
        .map(|scope| scope.name())
        .collect::<Vec<_>>()
        .join(", ")
}

fn in_scope(
    named: &Named,
    declared: &[Scope],
    kind: &'static str,
    name: &str,
) -> Result<(), PluginRefusal> {
    if declared.contains(&named.scope()) {
        Ok(())
    } else {
        Err(PluginRefusal::Scope {
            subject: named.to_string(),
            scope: named.scope().name(),
            kind,
            name: name.to_owned(),
            scopes: scope_names(declared),
        })
    }
}

/// The ports a run reads and starts programs through.
pub(crate) struct RunPorts<'p> {
    pub files: &'p dyn ReadFiles,
    pub programs: &'p dyn RunPrograms,
    pub tracer: &'p dyn CommandTracer,
    pub start: &'p std::path::Path,
    pub program: &'static str,
    pub interrupts: &'p Interrupts,
}

/// Reads each environment `named` mentions, once, as an action's capture reads it.
fn read_environments(
    ports: &RunPorts<'_>,
    workspace: &Loaded,
    named: &[Named],
) -> Result<Vec<EnvironmentRead>, PluginRefusal> {
    let mut reads: Vec<EnvironmentRead> = Vec::new();
    for subject in named {
        let Some(environment) = subject.environment() else {
            continue;
        };
        if reads.iter().any(|read| read.name == environment) {
            continue;
        }
        let read = selection::read_environment(
            ports.files,
            &NonInteractive(ports.programs),
            ports.tracer,
            workspace,
            environment,
            ports.program,
        )
        .map_err(|refusal| PluginRefusal::Selection {
            subject: subject.to_string(),
            refusal,
        })?;
        reads.push(read);
    }
    Ok(reads)
}

/// The requests the dashboard would send the observer `observation` of `owner` for `named`, in the order named,
/// over the snapshot `environments` read under `workspace`.
pub(crate) fn observation_plan(
    workspace: &Loaded,
    environments: &[EnvironmentRead],
    owner: &str,
    observation: &PluginObservation,
    named: &[Named],
) -> Result<Plan, PluginRefusal> {
    let mut subjects = Vec::new();
    for subject in named {
        in_scope(
            subject,
            &observation.scopes,
            "observation",
            &format!("{owner}/{}", observation.id),
        )?;
        let refused = |refusal| PluginRefusal::Selection {
            subject: subject.to_string(),
            refusal,
        };
        let read = environments
            .iter()
            .find(|read| Some(read.name.as_str()) == subject.environment())
            .ok_or_else(|| {
                refused(Refusal::Missing {
                    target: subject.to_string(),
                })
            })?;
        let snapshot = Snapshot {
            workspace,
            environments: std::slice::from_ref(read),
        };
        let found = observation::subjects(&snapshot, &[subject.scope()]);
        let place = |candidate: &Subject| match (subject, candidate) {
            (Named::Environment(_), Subject::Environment(_)) => true,
            (
                Named::Worktree { repository, .. },
                Subject::Worktree {
                    repository: own, ..
                },
            ) => own.repository.name == *repository,
            _ => false,
        };
        if let Some(present) = found.present.into_iter().find(place) {
            subjects.push(present);
            continue;
        }
        let repository = match subject {
            Named::Worktree { repository, .. } => Some(repository.as_str()),
            _ => None,
        };
        let refusal = found
            .unavailable
            .into_iter()
            .find(|unavailable| {
                unavailable.repository.is_none() || unavailable.repository.as_deref() == repository
            })
            .map_or(
                Refusal::Missing {
                    target: subject.to_string(),
                },
                |unavailable| unavailable.refusal,
            );
        return Err(refused(refusal));
    }
    let info = selection::workspace_info(workspace).map_err(PluginRefusal::Workspace)?;
    Ok(observation::plan(owner, &observation.id, &info, subjects))
}

/// One batch as it was sent and answered.
pub(crate) struct BatchRun {
    pub request: Vec<u8>,
    /// `None` when the program was not started.
    pub exchanged: Option<Exchanged>,
    pub result: Result<Vec<(Subject, ItemOutcome)>, ChunkError>,
    pub subjects: Vec<Subject>,
}

fn exchange(
    ports: &RunPorts<'_>,
    registry: &PluginRegistry,
    source: &PluginSource,
    observation: &PluginObservation,
    batch: &Batch,
) -> BatchRun {
    let cancelled = || ports.interrupts.pending();
    // The interrupt is taken over so that `cancelled` sees it and the exchange stops the program, which runs in a
    // session of its own and never receives the terminal's interrupt.
    ports.interrupts.defer();
    let (result, exchanged) = chunk::exchange(
        &ChunkPorts {
            files: ports.files,
            programs: ports.programs,
            tracer: ports.tracer,
            cancelled: &cancelled,
        },
        registry,
        source,
        observation,
        batch,
    );
    ports.interrupts.release();
    BatchRun {
        request: batch.request.clone(),
        exchanged,
        result,
        subjects: batch.subjects(),
    }
}

/// What `observe` prepared, before anything ran.
pub(crate) struct Observe<'r> {
    pub registry: &'r PluginRegistry,
    pub source: &'r PluginSource,
    pub observation: &'r PluginObservation,
    pub plan: Plan,
}

/// Selects the observation `name` and plans its requests for `subjects`.
pub(crate) fn prepare_observe<'r>(
    ports: &RunPorts<'_>,
    workspace: &Loaded,
    registry: &'r PluginRegistry,
    name: &str,
    subjects: &[String],
) -> Result<Observe<'r>, PluginRefusal> {
    let (plugin, id) = split(name)?;
    let source = enabled(registry, plugin)?;
    let observation = source
        .observations
        .iter()
        .find(|observation| observation.id == id)
        .ok_or_else(|| PluginRefusal::NoContribution {
            plugin: plugin.to_owned(),
            kind: "observation",
            id: id.to_owned(),
        })?;
    let named: Vec<Named> = subjects
        .iter()
        .map(|text| Named::parse(workspace, text))
        .collect();
    for subject in &named {
        in_scope(subject, &observation.scopes, "observation", name)?;
    }
    listed_environments(workspace, ports.files, &named)?;
    let environments = read_environments(ports, workspace, &named)?;
    let plan = observation_plan(workspace, &environments, plugin, observation, &named)?;
    Ok(Observe {
        registry,
        source,
        observation,
        plan,
    })
}

impl Observe<'_> {
    /// Sends each batch once, in order.
    pub(crate) fn run(&self, ports: &RunPorts<'_>) -> Vec<BatchRun> {
        self.plan
            .batches
            .iter()
            .map(|batch| exchange(ports, self.registry, self.source, self.observation, batch))
            .collect()
    }
}

/// Whether a decoded item is one the dashboard marks failed.
pub(crate) fn item_failed(outcome: &ItemOutcome) -> bool {
    !matches!(outcome, ItemOutcome::Spans { .. } | ItemOutcome::Empty)
}

/// A decoded item as JSON: its kind, its spans or reason, and whether it returned a target, with its value only
/// under `show_target`.
pub(crate) fn item_json(subject: &Subject, outcome: &ItemOutcome, show_target: bool) -> Value {
    let name = subject_name(subject);
    match outcome {
        ItemOutcome::Spans { spans, target } => json!({
            "subject": name,
            "result": "spans",
            "spans": spans.iter().map(|span| json!({"text": span.text, "tone": span.tone.name()})).collect::<Vec<_>>(),
            "target": target_json(target.as_ref(), show_target),
        }),
        ItemOutcome::Empty => json!({"subject": name, "result": "empty"}),
        ItemOutcome::Reported(reason) if reason.is_empty() => {
            json!({"subject": name, "result": "error", "reason": null})
        }
        ItemOutcome::Reported(reason) => {
            json!({"subject": name, "result": "error", "reason": reason})
        }
        failed => json!({
            "subject": name,
            "result": "invalid",
            "reason": failed.decode_failure(),
        }),
    }
}

fn target_json(target: Option<&Target>, show: bool) -> Value {
    match (target, show) {
        (None, _) => Value::Bool(false),
        (Some(target), true) => Value::Object(target.object().clone()),
        (Some(_), false) => Value::Bool(true),
    }
}

/// A decoded item as one line of text.
pub(crate) fn item_text(subject: &Subject, outcome: &ItemOutcome, show_target: bool) -> String {
    let name = subject_name(subject);
    match outcome {
        ItemOutcome::Spans { spans, target } => {
            let spans: Vec<String> = spans
                .iter()
                .map(|span| format!("[{}] {}", span.tone.name(), span.text))
                .collect();
            let target = match (target, show_target) {
                (None, _) => "no target".to_owned(),
                (Some(target), true) => {
                    format!(
                        "target {}",
                        crate::dashboard::text::one_line(
                            &Value::Object(target.object().clone()).to_string()
                        )
                    )
                }
                (Some(_), false) => "target returned".to_owned(),
            };
            format!("{name}: spans {}; {target}", spans.join(" "))
        }
        ItemOutcome::Empty => format!("{name}: empty"),
        ItemOutcome::Reported(reason) if reason.is_empty() => format!("{name}: error"),
        ItemOutcome::Reported(reason) => format!("{name}: error: {reason}"),
        failed => format!(
            "{name}: invalid: {}",
            failed.decode_failure().unwrap_or_default()
        ),
    }
}

/// The reply as text, or `None` when the program was not started or answered nothing usable.
pub(crate) fn reply_json(exchanged: Option<&Exchanged>, show_target: bool) -> Value {
    exchanged.map_or(Value::Null, |exchanged| {
        let raw = String::from_utf8_lossy(&exchanged.reply).into_owned();
        if show_target || raw.trim().is_empty() {
            return Value::String(raw);
        }
        redacted(&raw).map_or(Value::Null, Value::String)
    })
}

/// An observer reply with the value of every `target` key, wherever it sits, replaced by `true`, or `None` when
/// the reply is not one JSON object, so that a target it may hold cannot be found and hidden. A target is private
/// to the plugin, so its value is printed only when asked.
fn redacted(raw: &str) -> Option<String> {
    let mut reply: Value = serde_json::from_str(raw).ok()?;
    if !reply.is_object() {
        return None;
    }
    let hid = hide_targets(&mut reply);
    // The raw bytes are kept only when nothing in them can name a target; a repeated key, say, decodes to its
    // last value and could hide an earlier one.
    Some(if hid || raw.contains("target") {
        reply.to_string()
    } else {
        raw.to_owned()
    })
}

/// Replaces the value of each `target` key under `value` by `true`, and answers whether there was one.
fn hide_targets(value: &mut Value) -> bool {
    match value {
        Value::Object(object) => {
            let mut hid = false;
            for (key, inner) in object.iter_mut() {
                if key == "target" {
                    *inner = Value::Bool(true);
                    hid = true;
                } else {
                    hid |= hide_targets(inner);
                }
            }
            hid
        }
        Value::Array(items) => items
            .iter_mut()
            .fold(false, |hid, item| hide_targets(item) | hid),
        _ => false,
    }
}

/// The request bytes as a JSON value; a request is always JSON this program encoded.
pub(crate) fn request_value(request: &[u8]) -> Value {
    serde_json::from_slice(request).unwrap_or(Value::Null)
}

/// What `act` prepared, before anything ran.
pub(crate) struct Act<'r> {
    pub registry: &'r PluginRegistry,
    pub source: &'r PluginSource,
    pub plugin: String,
    pub action: &'r PluginAction,
    pub observation: Option<&'r PluginObservation>,
    pub subject: Named,
    pub captured: Captured,
    /// The request without a target.
    pub request: Value,
    pub workspace: WorkspaceInfo,
}

/// Selects the action `name` and captures `subject` as the dashboard captures a selection.
pub(crate) fn prepare_act<'r>(
    ports: &RunPorts<'_>,
    workspace: &Loaded,
    registry: &'r PluginRegistry,
    name: &str,
    subject: &str,
) -> Result<Act<'r>, PluginRefusal> {
    let (plugin, id) = split(name)?;
    let source = enabled(registry, plugin)?;
    let action = source
        .actions
        .iter()
        .find(|action| action.id == id)
        .ok_or_else(|| PluginRefusal::NoContribution {
            plugin: plugin.to_owned(),
            kind: "action",
            id: id.to_owned(),
        })?;
    if !source.requirement_met(action) {
        return Err(PluginRefusal::Requirement(
            name.to_owned(),
            action.requires.clone().unwrap_or_default(),
        ));
    }
    let observation = action.requires.as_ref().and_then(|required| {
        source
            .observations
            .iter()
            .find(|observation| observation.id == *required)
    });
    let subject = Named::parse(workspace, subject);
    in_scope(&subject, &action.scopes, "action", name)?;
    listed_environments(workspace, ports.files, std::slice::from_ref(&subject))?;
    let captured = selection::capture(
        ports.files,
        &NonInteractive(ports.programs),
        ports.tracer,
        ports.start,
        &subject.focus(),
        subject.scope(),
        ports.program,
    )
    .map_err(|refusal| PluginRefusal::Selection {
        subject: subject.to_string(),
        refusal,
    })?;
    let request = request_json(&captured.context, &action.id);
    let workspace = captured.context.workspace.clone();
    Ok(Act {
        registry,
        source,
        plugin: plugin.to_owned(),
        action,
        observation,
        subject,
        captured,
        request,
        workspace,
    })
}

/// How an action run went.
pub(crate) struct ActRun {
    /// The observer's run for an action with `requires`.
    pub observed: Option<BatchRun>,
    /// The request built for the program, target included; `None` when the run stopped before building it.
    pub prepared: Option<Vec<u8>>,
    /// The request as sent: the same bytes, once the program was started; `None` when nothing was started.
    pub sent: Option<Vec<u8>>,
    /// The target the request carried.
    pub target: Option<Map<String, Value>>,
    /// The background exchange, when one ran.
    pub exchanged: Option<Exchanged>,
    /// `None` when an action with `requires` had no target to run with.
    pub ended: Option<Ended>,
}

impl Act<'_> {
    /// The subject the required observer is asked about: the selection the action was captured at.
    fn observed_subject(&self) -> Option<Subject> {
        match &self.captured.context.selection {
            Selection::Environment(environment) => Some(Subject::Environment(environment.clone())),
            Selection::Worktree {
                environment,
                repository,
            } => Some(Subject::Worktree {
                environment: environment.name.clone(),
                environment_path: environment.path.clone(),
                repository: repository.clone(),
            }),
            Selection::Workspace | Selection::Standalone(_) => None,
        }
    }

    /// Runs the required observer, if any, then confirms the selection and launches the program once. A terminal
    /// action is lent the terminal `terminal` opens.
    pub(crate) fn run(&self, ports: &RunPorts<'_>, terminal: &dyn OpenTerminal) -> ActRun {
        let mut run = ActRun {
            observed: None,
            prepared: None,
            sent: None,
            target: None,
            exchanged: None,
            ended: None,
        };
        let mut request = self.request.clone();
        if let Some(observation) = self.observation {
            let subjects: Vec<Subject> = self.observed_subject().into_iter().collect();
            let plan = observation::plan(&self.plugin, &observation.id, &self.workspace, subjects);
            let Some(batch) = plan.batches.first() else {
                return run;
            };
            let observed = exchange(ports, self.registry, self.source, observation, batch);
            let target = match &observed.result {
                Ok(items) => items.iter().find_map(|(_, outcome)| match outcome {
                    ItemOutcome::Spans {
                        target: Some(target),
                        ..
                    } => Some(target.object().clone()),
                    _ => None,
                }),
                Err(_) => None,
            };
            run.observed = Some(observed);
            let Some(target) = target else {
                return run;
            };
            request["target"] = Value::Object(target.clone());
            run.target = Some(target);
        }
        let request = request.to_string().into_bytes();
        run.prepared = Some(request.clone());
        let ended = action::traced(
            ports.tracer,
            &self.plugin,
            &self.action.id,
            self.captured.scope,
            |context| {
                let programs = NonInteractive(ports.programs);
                let checks = ConfirmPorts {
                    files: ports.files,
                    programs: &programs,
                    tracer: ports.tracer,
                    start: ports.start,
                    program: ports.program,
                };
                if let Err(ended) =
                    action::confirm(&checks, self.registry, self.source, &self.captured)
                {
                    return ended;
                }
                match self.action.mode {
                    Mode::Background => {
                        if ports.interrupts.pending() {
                            return Ended::Failed(crate::programs::Outcome::Cancelled);
                        }
                        let cancelled = || ports.interrupts.pending();
                        ports.interrupts.defer();
                        let exchanged = programs::background(
                            &programs,
                            self.action.command.argv(),
                            &self.source.directory,
                            &request,
                            context,
                            &cancelled,
                        );
                        ports.interrupts.release();
                        if started(&exchanged.outcome) {
                            run.sent = Some(request.clone());
                        }
                        let ended = background_ended(exchanged.outcome);
                        run.exchanged = Some(exchanged);
                        ended
                    }
                    Mode::Terminal => {
                        let (ended, launched) = self.lend(ports, terminal, &request, context);
                        if launched {
                            run.sent = Some(request.clone());
                        }
                        ended
                    }
                }
            },
        );
        run.ended = Some(ended);
        run
    }

    /// Hands the terminal to the program. The interrupt is taken over from before the terminal is opened until
    /// after it is restored, so an interrupt sent to the command in between still leaves the terminal as it was.
    fn lend(
        &self,
        ports: &RunPorts<'_>,
        terminal: &dyn OpenTerminal,
        request: &[u8],
        context: Option<(String, Option<String>)>,
    ) -> (Ended, bool) {
        ports.interrupts.defer();
        let ended = self.lend_held(ports, terminal, request, context);
        ports.interrupts.release();
        ended
    }

    fn lend_held(
        &self,
        ports: &RunPorts<'_>,
        terminal: &dyn OpenTerminal,
        request: &[u8],
        context: Option<(String, Option<String>)>,
    ) -> (Ended, bool) {
        let mut opened = match terminal.open() {
            Ok(opened) => opened,
            Err(OpenError::NoTerminal) => {
                return (
                    Ended::Failed(crate::programs::Outcome::LaunchError(
                        std::io::ErrorKind::NotConnected,
                    )),
                    false,
                );
            }
            Err(OpenError::Io(error)) => {
                return (
                    Ended::Failed(crate::programs::Outcome::LaunchError(error.kind())),
                    false,
                );
            }
        };
        let loan = match opened.lend(request) {
            Ok(loan) => loan,
            Err(error) => {
                return (
                    Ended::Failed(crate::programs::Outcome::LaunchError(error.kind())),
                    false,
                );
            }
        };
        let mut env: Vec<(OsString, OsString)> = Vec::new();
        let mut remove: Vec<OsString> = Vec::new();
        trace::lay_context(context, &mut env, &mut remove);
        let env: Vec<_> = env
            .iter()
            .map(|(name, value)| (name.as_os_str(), value.as_os_str()))
            .collect();
        let remove: Vec<_> = remove.iter().map(OsString::as_os_str).collect();
        let argv: Vec<OsString> = self
            .action
            .command
            .argv()
            .iter()
            .map(OsString::from)
            .collect();
        if ports.interrupts.pending() {
            return (Ended::Failed(crate::programs::Outcome::Cancelled), false);
        }
        let outcome = programs::terminal(
            ports.programs,
            &argv,
            &self.source.directory,
            &env,
            &remove,
            &loan,
            ports.interrupts,
        );
        drop(loan);
        // Dropping the terminal restores it as it was before it was opened.
        drop(opened);
        let launched = started(&outcome);
        (terminal_ended(Some(outcome)), launched)
    }
}

/// The notice text of an action that never ran because its observer gave no target.
pub(crate) fn needs_target() -> &'static str {
    NEEDS_TARGET
}

pub(crate) mod render;

#[cfg(test)]
mod tests;

/// Whether an exchange that ended with `outcome` started the program: it was neither refused nor unable to start.
/// A cancel noted before the launch is caught by the caller, so a cancelled exchange had started it.
fn started(outcome: &crate::programs::Outcome) -> bool {
    !matches!(
        outcome,
        crate::programs::Outcome::Refused(_) | crate::programs::Outcome::LaunchError(_)
    )
}
