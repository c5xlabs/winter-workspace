//! Run one observation of an enabled dashboard plugin over subjects named on the command line.

use clap::{Arg, ArgAction, ArgMatches};

use crate::arguments;
use crate::context::Context;
use crate::dashboard::plugins::load_plugins;
use crate::dashboard::plugins::run::{self, RunPorts, render};
use crate::diagnostics;
use crate::output;
use crate::registry::Registration;
use crate::termination::{CommandError, Termination};

pub(crate) const REGISTRATION: Registration = Registration::Command {
    validate: Some(|matches, _| {
        run::split(arguments::required::<String>(matches, "observation")?)
            .map(drop)
            .map_err(|error| Termination::Command(Box::new(CommandError::Plugin(error))))
    }),
    args,
    run,
    hidden: false,
};

fn args(command: clap::Command) -> clap::Command {
    let path = arguments::invocation(&command);
    command
        .after_help(format!(
            "Examples:\n  {path} builds/status beta/api beta/web --request-only"
        ))
        .about("Run a plugin's observation over subjects, as the dashboard does")
        .arg(
            Arg::new("observation")
                .value_name("PLUGIN/OBSERVATION")
                .required(true)
                .help("The plugin and the observation to run, joined by '/'"),
        )
        .arg(
            Arg::new("subjects")
                .value_name("SUBJECT")
                .required(true)
                .num_args(1..)
                .help("The subjects to observe"),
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
                .help("Print the result as one JSON document"),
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
    if matches.get_flag("request-only") {
        if json {
            return output::document(cx.out, &render::observe_request_document(&name, &observe));
        }
        for notice in render::observe_oversized_notices(&observe) {
            diagnostics::notice(cx.err, &notice);
        }
        return output::bytes(cx.out, &render::observe_request_bytes(&observe));
    }
    let batches = observe.run(&ports);
    let report = render::observe_report(&name, &observe, &batches, show);
    let written = if json {
        output::document(cx.out, &report.document)
    } else {
        output::text(cx.out, &report.text)
    };
    match written {
        Termination::Success if cx.interrupts.pending() => Termination::Interrupted,
        Termination::Success if report.failed => Termination::Reported,
        written => written,
    }
}
