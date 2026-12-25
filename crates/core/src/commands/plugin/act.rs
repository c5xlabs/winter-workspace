//! Run one action of an enabled dashboard plugin for a subject named on the command line.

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
        run::split(arguments::required::<String>(matches, "action")?)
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
            "Examples:\n  {path} builds/retry beta/api --request-only"
        ))
        .about("Run a plugin's action for one subject, as the dashboard does")
        .arg(
            Arg::new("action")
                .value_name("PLUGIN/ACTION")
                .required(true)
                .help("The plugin and the action to run, joined by '/'"),
        )
        .arg(
            Arg::new("subject")
                .value_name("SUBJECT")
                .required(true)
                .help("The subject the action runs for"),
        )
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
                .help("Print the result as one JSON document"),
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
    if matches.get_flag("request-only") {
        if let Some(notice) = render::act_request_notice(&act) {
            diagnostics::notice(cx.err, &notice);
        }
        if json {
            return output::document(cx.out, &render::act_request_document(&name, &act));
        }
        return output::bytes(cx.out, &render::act_request_bytes(&act));
    }
    let ran = act.run(&ports, cx.terminal);
    let written = if json {
        output::document(cx.out, &render::act_document(&name, &act, &ran, show))
    } else {
        output::text(cx.out, &render::act_text(&act, &ran, show))
    };
    match written {
        Termination::Success if cx.interrupts.pending() => Termination::Interrupted,
        Termination::Success if !render::act_succeeded(&ran) => Termination::Reported,
        written => written,
    }
}
