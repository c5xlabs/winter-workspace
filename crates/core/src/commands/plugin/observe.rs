//! Run one observation of an enabled dashboard plugin over subjects named on the command line.

use clap::{Arg, ArgAction, ArgMatches};
use serde_json::{Value, json};

use crate::arguments;
use crate::context::Context;
use crate::dashboard::plugins::load_plugins;
use crate::dashboard::plugins::run::{
    self, RunPorts, item_failed, item_json, item_text, reply_json, request_value, subject_name,
};
use crate::output;
use crate::registry::Registration;
use crate::termination::{CommandError, Termination};

pub(crate) const REGISTRATION: Registration = Registration::Command {
    args,
    run,
    hidden: false,
};

const OVERSIZED: &str = "the subject is too large to send even alone";

fn args(command: clap::Command) -> clap::Command {
    command
        .about("Run a plugin's observation over subjects, as the dashboard does")
        .arg(
            Arg::new("observation")
                .value_name("PLUGIN/OBSERVATION")
                .required(true),
        )
        .arg(
            Arg::new("subjects")
                .value_name("SUBJECT")
                .required(true)
                .num_args(1..),
        )
        .arg(
            Arg::new("request-only")
                .long("request-only")
                .action(ArgAction::SetTrue)
                .help("Print each request the dashboard would send, and run nothing"),
        )
        .arg(
            Arg::new("show-target")
                .long("show-target")
                .action(ArgAction::SetTrue)
                .help("Print the value of each target returned"),
        )
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Print the requests, raw replies, and decoded results as one JSON document"),
        )
}

fn run(matches: &ArgMatches, cx: &mut Context<'_>) -> Termination {
    let name = match arguments::required::<String>(matches, "observation") {
        Ok(name) => name.clone(),
        Err(ended) => return ended,
    };
    let subjects: Vec<String> = matches
        .get_many::<String>("subjects")
        .map(|values| values.cloned().collect())
        .unwrap_or_default();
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
    let observe = match run::prepare_observe(&ports, &workspace, &registry, &name, &subjects) {
        Ok(observe) => observe,
        Err(refusal) => return Termination::Command(Box::new(CommandError::Plugin(refusal))),
    };
    let oversized: Vec<String> = observe.plan.oversized.iter().map(subject_name).collect();
    if matches.get_flag("request-only") {
        if json {
            let requests: Vec<Value> = observe
                .plan
                .batches
                .iter()
                .map(|batch| request_value(&batch.request))
                .collect();
            return output::document(
                cx.out,
                &json!({"observation": name, "requests": requests, "oversized": oversized}),
            );
        }
        let mut bytes = Vec::new();
        for batch in &observe.plan.batches {
            bytes.extend_from_slice(&batch.request);
            bytes.push(b'\n');
        }
        for subject in &oversized {
            let _ = output::line(cx.err, &format!("{subject}: {OVERSIZED}"));
        }
        return output::bytes(cx.out, &bytes);
    }
    let batches = observe.run(&ports);
    let mut failed = !oversized.is_empty();
    let mut text = String::new();
    let mut documents = Vec::new();
    for batch in &batches {
        let (items, error) = match &batch.result {
            Ok(items) => {
                failed |= items.iter().any(|(_, outcome)| item_failed(outcome));
                for (subject, outcome) in items {
                    text.push_str(&item_text(subject, outcome, show));
                    text.push('\n');
                }
                (
                    items
                        .iter()
                        .map(|(subject, outcome)| item_json(subject, outcome, show))
                        .collect::<Vec<_>>(),
                    None,
                )
            }
            Err(error) => {
                failed = true;
                for subject in &batch.subjects {
                    text.push_str(&format!(
                        "{}: batch failed: {error}\n",
                        subject_name(subject)
                    ));
                }
                (Vec::new(), Some(error.to_string()))
            }
        };
        documents.push(json!({
            "request": request_value(&batch.request),
            "reply": reply_json(batch.exchanged.as_ref()),
            "subjects": batch.subjects.iter().map(subject_name).collect::<Vec<_>>(),
            "error": error,
            "items": items,
        }));
    }
    for subject in &oversized {
        text.push_str(&format!("{subject}: {OVERSIZED}\n"));
    }
    let written = if json {
        output::document(
            cx.out,
            &json!({"observation": name, "batches": documents, "oversized": oversized}),
        )
    } else {
        output::text(cx.out, &text)
    };
    match written {
        Termination::Success if cx.interrupts.pending() => Termination::Interrupted,
        Termination::Success if failed => Termination::Reported,
        written => written,
    }
}
