//! Create a workspace in the caller's directory.

use crate::agents_md::{Conflict, Placement};
use crate::bootstrap::{CreateError, create};
use crate::context::Context;
use crate::diagnostics;
use crate::naming;
use crate::output;
use crate::registry::Registration;
use crate::termination::{CommandError, Termination};
use clap::{Arg, ArgAction, ArgMatches};

pub(crate) const REGISTRATION: Registration = Registration::Command {
    validate: None,
    args,
    run,
    hidden: false,
};

fn args(command: clap::Command) -> clap::Command {
    command
        .about("Create a workspace in the current directory")
        .arg(
            Arg::new("json")
                .long("json")
                .action(ArgAction::SetTrue)
                .help("Print the result as one JSON document"),
        )
}

fn run(matches: &ArgMatches, cx: &mut Context<'_>) -> Termination {
    let created = match create(
        cx.file_writer,
        cx.files,
        cx.cwd,
        cx.identity.version,
        cx.identity.invoked,
    ) {
        Ok(created) => created,
        Err(CreateError::Bootstrap(error)) => {
            return Termination::Command(Box::new(CommandError::Bootstrap(error)));
        }
        Err(CreateError::Config(error)) => return Termination::Config(error),
    };
    let (agents, agents_text) = match &created.agents_md {
        Placement::Created => ("created", "placed the workspace safety rules"),
        Placement::Updated => ("updated", "updated the workspace safety rules"),
        Placement::Unchanged => ("unchanged", "workspace safety rules already current"),
        Placement::Absent => unreachable!("placement always places or reports a conflict"),
        Placement::Conflict(conflict) => {
            let (path, reason) = match conflict {
                Conflict::MalformedBlock { path } => (path, "malformed safety block"),
                Conflict::NotUtf8 { path } => (path, "not UTF-8"),
            };
            diagnostics::notice(
                cx.err,
                &format!(
                    "warning: {}: {reason}; the rules were not placed",
                    path.display()
                ),
            );
            ("conflict", "conflict; rules not placed")
        }
    };
    if matches.get_flag("json") {
        output::document(
            cx.out,
            &serde_json::json!({"root": created.root.to_string_lossy(), "config": "created", "agents_md": agents}),
        )
    } else {
        output::text(
            cx.out,
            &format!(
                "created {}/.winter/config.toml\nAGENTS.md: {agents_text}\n{}",
                created.root.display(),
                naming::render(
                    "next, read `%program% context guide`, or declare repositories with `%program% repo add` and run `%program% setup`\n",
                    cx.identity.invoked
                )
            ),
        )
    }
}
