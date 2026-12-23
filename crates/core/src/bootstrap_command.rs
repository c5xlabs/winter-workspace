//! Shared reconciliation reporting for workspace setup and environment creation.

use crate::bootstrap::BootstrapError;
use crate::bootstrap::{self, InitEvent, TextStream};
use crate::config_load;
use crate::context::Context;
use crate::diagnostics::{self, Diagnostics};
use crate::env_create::{self, EnvInitError};
use crate::output;
use crate::pins::repin::RunEnd;
use crate::ports::Ports;
use crate::termination::{CommandError, Termination};

/// The file under the workspace root that `setup` locks for the whole reconciliation, so two runs in one
/// workspace take turns rather than race.
pub(crate) const SETUP_LOCK: &str = ".winter/setup.lock";

pub(crate) enum Target<'a> {
    Workspace,
    All,
    Environment(&'a str),
}

pub(crate) fn run(cx: &mut Context<'_>, target: Target<'_>, json: bool) -> Termination {
    // The lock is taken once the configuration loads, so a start outside any workspace or with a configuration
    // that does not load changes nothing; the reconciliation reports either itself.
    let root = match target {
        Target::Workspace | Target::All => config_load::load(cx.files, cx.cwd)
            .ok()
            .map(|workspace| workspace.root),
        Target::Environment(_) => None,
    };
    let _held = match root {
        Some(root) => {
            let path = root.join(SETUP_LOCK);
            let err = &mut *cx.err;
            let mut waiting = || {
                diagnostics::notice(
                    err,
                    &format!("waiting for another setup of {} to finish", root.display()),
                );
            };
            match cx.file_writer.hold(&path, &mut waiting) {
                Ok(held) => Some(held),
                Err(source) => {
                    return Termination::Command(Box::new(CommandError::Bootstrap(
                        BootstrapError::SetupLock { path, source },
                    )));
                }
            }
        }
        None => None,
    };
    let ports = Ports {
        files: cx.files,
        writer: cx.file_writer,
        programs: cx.programs,
        tracer: cx.tracer,
    };
    let mut diagnostics = Diagnostics {
        err: &mut *cx.err,
        log: cx.log,
        program: cx.identity.invoked,
    };
    let mut results = output::Results::new(&mut *cx.out);
    let mut sink = |event: &InitEvent, diagnostics: &mut Diagnostics<'_>| {
        if json {
            return results.event(&bootstrap::document(event));
        }
        match bootstrap::text(event) {
            Some((TextStream::Stdout, line)) => results.line(&line)?,
            Some((TextStream::Stderr, line)) => diagnostics::notice(diagnostics.err, &line),
            None => {}
        }
        Ok(())
    };
    let (env, start) = (cx.env, cx.cwd);
    let reconciled = match target {
        Target::Environment(name) => {
            env_create::init_env(&ports, env, &mut diagnostics, start, name, &mut sink)
        }
        Target::All => {
            env_create::init_all(&ports, env, cx.homes, &mut diagnostics, start, &mut sink)
        }
        Target::Workspace => {
            bootstrap::reconcile(&ports, env, cx.homes, &mut diagnostics, start, &mut sink)
                .map_err(EnvInitError::from)
        }
    };
    match reconciled {
        Ok(RunEnd::Completed { success: true }) => Termination::Success,
        Ok(RunEnd::Completed { success: false }) => Termination::Reported,
        Ok(RunEnd::Stopped(termination)) => termination,
        Err(EnvInitError::Config(error)) => Termination::Config(error),
        Err(EnvInitError::EnvName(error)) => {
            Termination::Command(Box::new(CommandError::EnvName(error)))
        }
        Err(EnvInitError::Refused(error)) => {
            Termination::Command(Box::new(CommandError::Bootstrap(error)))
        }
        Err(EnvInitError::Repo(error)) => Termination::Repo(error),
        Err(EnvInitError::Internal(error)) => Termination::Internal(error),
    }
}
