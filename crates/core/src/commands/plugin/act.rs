//! Run one action of an enabled dashboard plugin for a subject named on the command line.

use clap::{Arg, ArgAction, ArgMatches};
use serde_json::{Value, json};

use crate::arguments;
use crate::context::Context;
use crate::dashboard::plugins::load_plugins;
use crate::dashboard::plugins::report::mode;
use crate::dashboard::plugins::run::{
    self, RunPorts, item_json, needs_target, reply_json, request_value,
};
use crate::output;
use crate::registry::Registration;
use crate::termination::{CommandError, Termination};

pub(crate) const REGISTRATION: Registration = Registration::Command {
    args,
    run,
    hidden: false,
};

fn args(command: clap::Command) -> clap::Command {
    command
        .about("Run a plugin's action for one subject, as the dashboard does")
        .arg(
            Arg::new("action")
                .value_name("PLUGIN/ACTION")
                .required(true),
        )
        .arg(Arg::new("subject").value_name("SUBJECT").required(true))
        .arg(
            Arg::new("request-only")
                .long("request-only")
                .action(ArgAction::SetTrue)
                .help("Print the request the dashboard would send, and run nothing"),
        )
        .arg(
            Arg::new("show-target")
                .long("show-target")
                .action(ArgAction::SetTrue)
                .help("Print the value of the target the observer returned"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Print the request, raw reply, and outcome as one JSON document"),
        )
}

fn run(matches: &ArgMatches, cx: &mut Context<'_>) -> Termination {
    let name = match arguments::required::<String>(matches, "action") {
        Ok(name) => name.clone(),
        Err(ended) => return ended,
    };
    let subject = match arguments::required::<String>(matches, "subject") {
        Ok(subject) => subject.clone(),
        Err(ended) => return ended,
    };
    let (json, show) = (matches.get_flag("json"), matches.get_flag("show-target"));
    let (workspace, registry) = match load_plugins(cx.files, cx.homes, cx.cwd) {
        Ok(loaded) => loaded,
        Err(error) => return Termination::Config(Box::new(error)),
    };
    let ports = RunPorts {
        files: cx.files,
        programs: cx.programs,
        tracer: cx.tracer,
        start: cx.cwd,
        program: cx.identity.invoked,
        interrupts: cx.interrupts,
    };
    let act = match run::prepare_act(&ports, &workspace, &registry, &name, &subject) {
        Ok(act) => act,
        Err(refusal) => return Termination::Command(Box::new(CommandError::Plugin(refusal))),
    };
    let requires = act.action.requires.clone();
    if matches.get_flag("request-only") {
        if let Some(observer) = &requires {
            let _ = output::line(
                cx.err,
                &format!(
                    "a run adds the `target` that observation {observer} returns for {}",
                    act.subject
                ),
            );
        }
        if json {
            return output::document(
                cx.out,
                &json!({"action": name, "subject": act.subject.to_string(), "request": act.request, "requires": requires}),
            );
        }
        let mut bytes = act.request.to_string().into_bytes();
        bytes.push(b'\n');
        return output::bytes(cx.out, &bytes);
    }
    let ran = act.run(&ports, cx.terminal);
    let observation = ran.observed.as_ref().map(|observed| {
        let (items, error) = match &observed.result {
            Ok(items) => (
                items
                    .iter()
                    .map(|(subject, outcome)| item_json(subject, outcome, show))
                    .collect::<Vec<_>>(),
                None,
            ),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        json!({
            "request": request_value(&observed.request),
            "reply": reply_json(observed.exchanged.as_ref()),
            "error": error,
            "items": items,
        })
    });
    let target = match (&ran.target, show) {
        (None, _) => Value::Bool(false),
        (Some(target), true) => Value::Object(target.clone()),
        (Some(_), false) => Value::Bool(true),
    };
    let title = act.action.title.clone();
    let (summary, succeeded, kind, reason) = match &ran.ended {
        None => (
            format!("{title} did not run: {}", needs_target()),
            false,
            "no_target",
            Some(needs_target().to_owned()),
        ),
        Some(ended) => (
            ended.summary(&title),
            matches!(ended, run::Ended::Succeeded),
            ended.kind(),
            (!matches!(ended, run::Ended::Succeeded)).then(|| ended.reason()),
        ),
    };
    let written = if json {
        let mut request = ran
            .sent
            .as_deref()
            .map_or(act.request.clone(), request_value);
        if let Value::Object(object) = &mut request {
            object.remove("target");
        }
        output::document(
            cx.out,
            &json!({
                "action": name,
                "subject": act.subject.to_string(),
                "mode": mode(act.action.mode),
                "observation": observation,
                "target": target,
                "request": request,
                "sent": ran.sent.is_some(),
                "reply": reply_json(ran.exchanged.as_ref()),
                "outcome": kind,
                "reason": reason,
                "summary": summary,
            }),
        )
    } else {
        let mut text = String::new();
        if let Some(observed) = &ran.observed {
            match &observed.result {
                Ok(items) => {
                    for (subject, outcome) in items {
                        text.push_str(&format!(
                            "observation: {}\n",
                            run::item_text(subject, outcome, show)
                        ));
                    }
                }
                Err(error) => text.push_str(&format!("observation failed: {error}\n")),
            }
        }
        text.push_str(&summary);
        text.push('\n');
        output::text(cx.out, &text)
    };
    match written {
        Termination::Success if cx.interrupts.pending() => Termination::Interrupted,
        Termination::Success if !succeeded => Termination::Reported,
        written => written,
    }
}
