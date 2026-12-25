//! List every plugin declaration the dashboard would find at launch, and why each is or is not enabled.

use clap::{Arg, ArgAction, ArgMatches};

use crate::context::Context;
use crate::dashboard::plugins::{load_plugins, report};
use crate::output;
use crate::registry::Registration;
use crate::termination::Termination;

pub(crate) const REGISTRATION: Registration = Registration::Command {
    validate: None,
    args,
    run,
    hidden: false,
};

fn args(command: clap::Command) -> clap::Command {
    command
        .about("List the dashboard's plugins and why each is or is not enabled")
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Print the result as one JSON document"),
        )
}

fn run(matches: &ArgMatches, cx: &mut Context<'_>) -> Termination {
    let (_, registry) = match load_plugins(cx.files, cx.homes, cx.cwd) {
        Ok(loaded) => loaded,
        Err(error) => return Termination::Config(Box::new(error)),
    };
    if matches.get_flag("json") {
        output::document(cx.out, &report::document(&registry))
    } else {
        output::text(cx.out, &report::text(&registry))
    }
}
