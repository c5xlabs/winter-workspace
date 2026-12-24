//! Starting or stopping every service of one environment, which is always named: never the workspace's own services,
//! and never those of several environments.

use std::time::Duration;

use super::actions::{Completion, Failure, run, succeeded};
use super::inventory::{Address, Instance, literal};
use super::{Row, Snapshot, State, Update, WORKSPACE_SCOPE, clean, collect};
use crate::config_load;
use crate::dashboard::programs::NonInteractive;
use crate::dashboard::work::{Outcome, Work, WorkKind, WorkerPorts};
use crate::diagnostics::Diagnostics;
use crate::process::Interrupts;
use crate::services::dispatch::{DispatchPorts, Verb};
use crate::services::{self, ReadDeclared};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Start,
    Stop,
}

/// The services of one environment as they were observed, which must still hold when the worker acts.
pub(super) struct Whole {
    change: Change,
    root: std::path::PathBuf,
    scope: String,
    services: Vec<(Address, Instance)>,
}

/// The services of `scope`, sorted, or why they cannot be acted on together.
fn observed(data: &Snapshot, scope: &str) -> Result<Vec<(Address, Instance)>, String> {
    let rows = || data.rows.iter().filter(|row| row.scope == scope);
    let unsure = |row: &&Row| {
        row.foreign
            || row.unavailable.is_some()
            || row.status.state == State::Unknown
            || !row.uses_invocation_client()
    };
    if let Some(row) = rows().find(unsure) {
        return Err(format!(
            "{}/{} cannot be verified; act on the others one by one",
            clean(scope),
            clean(&row.status.name)
        ));
    }
    let mut services: Vec<_> = rows()
        .map(|row| (Address::of(row), Instance::from(row)))
        .collect();
    services.sort_by(|(a, x), (b, y)| (a, &x.handle).cmp(&(b, &y.handle)));
    Ok(services)
}

impl Whole {
    /// The services of the environment `scope`, all of which are to be changed, or why they are not.
    pub(super) fn new(data: &Snapshot, scope: &str, change: Change) -> Result<Self, String> {
        if scope == WORKSPACE_SCOPE || !literal(scope) {
            return Err("Select a service of an environment".to_owned());
        }
        let services = observed(data, scope)?;
        let running = |row: &Row| row.status.state == State::Running;
        let left = |row: &Row| {
            row.scope == scope
                && match change {
                    Change::Start => row.declared && !row.utility && !running(row),
                    // What ended by itself can still hold a container, a pane, or a log.
                    Change::Stop => running(row) || row.status.handle.is_some(),
                }
        };
        if !data.rows.iter().any(left) {
            return Err(match change {
                Change::Start => format!("Every service of {scope} is running"),
                Change::Stop => format!("No service of {scope} is running"),
            });
        }
        Ok(Self {
            change,
            root: data.root.clone(),
            scope: scope.to_owned(),
            services,
        })
    }

    pub(super) fn scope(&self) -> &str {
        &self.scope
    }

    /// Starts the worker, and answers the words shown while it runs.
    pub(super) fn begin(self, id: u64, work: &mut Work<'_, '_>) -> String {
        let (verb, label) = match self.change {
            Change::Start => ("Starting", "Up all of"),
            Change::Stop => ("Stopping", "Down all of"),
        };
        let progress = format!(" {verb} every service of {}…", clean(&self.scope));
        work.start(
            id,
            WorkKind::ServiceAction,
            "dashboard service action",
            move |ports, _| {
                let result = self.execute(ports);
                Outcome::Services(Update::Action(Completion {
                    label,
                    target: self.scope,
                    result,
                }))
            },
        );
        progress
    }

    fn execute(&self, worker: &WorkerPorts<'_>) -> Result<(), Failure> {
        let workspace =
            config_load::load(worker.files, worker.start).map_err(|_| Failure::Unverified)?;
        if workspace.root != self.root {
            return Err(Failure::Changed);
        }
        let patterns = [self.scope.clone()];
        let mut fresh = Snapshot::default();
        collect::read(worker, &workspace, &patterns, &mut Vec::new(), &mut fresh)
            .map_err(|_| Failure::Unverified)?;
        if !fresh.problems.is_empty() {
            return Err(Failure::Unverified);
        }
        if (worker.cancelled)()
            || observed(&fresh, &self.scope).map_err(|_| Failure::Changed)? != self.services
        {
            return Err(Failure::Changed);
        }

        let ports = DispatchPorts {
            providers: &services::builtin(),
            workspace: &workspace,
            snapshot: worker.env,
            files: worker.files,
            programs: &NonInteractive(worker.programs),
            host: worker.host,
            interrupts: &Interrupts::new(),
        };
        // Provider output can contain launch configuration; never replay it into the terminal.
        let diag = &mut Diagnostics {
            err: &mut std::io::sink(),
            log: worker.log,
            program: worker.program,
        };
        let active = services::active(&ports).map_err(|_| Failure::Unverified)?;
        let index = services::declared_index(&ports, diag, &active, ReadDeclared::Always);
        let verb = match self.change {
            Change::Start => Verb::Up {
                budget: Duration::from_secs(120),
            },
            Change::Stop => Verb::Down,
        };
        let cells = run(worker, &ports, diag, &index, verb, &self.scope, &patterns)?;
        if cells.is_empty() || cells.iter().any(|cell| cell.target.scope != self.scope) {
            return Err(Failure::Refused);
        }
        // The first failure says more than the calls that were not made because of it.
        cells
            .iter()
            .map(succeeded)
            .filter_map(Result::err)
            .min_by_key(|failure| matches!(failure, Failure::Refused))
            .map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::path::Path;
    use std::sync::Mutex;

    use super::super::actions::Failure;
    use super::*;
    use crate::files::MemoryFiles;
    use crate::logging::Log;
    use crate::process::ProcessEnv;
    use crate::programs::{Call, Ended, Exit, Finished, RunPrograms};
    use crate::services::host::{MemoryHost, ProviderHost};
    use crate::trace::NoTrace;

    const FILE: &str = "/ws/.winter/config/service-docker/env.yml";

    /// A docker that has both containers once it was told to start them. It keeps each call but those that only look.
    #[derive(Default)]
    struct Docker {
        running: Mutex<bool>,
        fails: bool,
        made: Mutex<Vec<String>>,
    }

    impl RunPrograms for Docker {
        fn stream_until(
            &self,
            call: &Call<'_>,
            _: &(dyn Fn() -> bool + Sync),
            _: &mut dyn FnMut(&[u8]),
        ) -> io::Result<Ended> {
            Ok(Ended::Exit(self.run(call)?.exit))
        }

        fn run(&self, call: &Call<'_>) -> io::Result<Finished> {
            let line: Vec<_> = call.args.iter().map(|arg| arg.to_string_lossy()).collect();
            let looks = line.iter().any(|word| word == "ps" || word == "config");
            if !looks {
                self.made.lock().expect("made").push(line.join(" "));
                *self.running.lock().expect("running") = !self.fails;
            }
            let running = *self.running.lock().expect("running");
            let stdout = if line.iter().any(|word| word == "compose") && looks && running {
                "{\"Service\":\"api\",\"ID\":\"one\",\"State\":\"running\"}\n\
                 {\"Service\":\"web\",\"ID\":\"two\",\"State\":\"running\"}\n"
            } else {
                ""
            };
            Ok(Finished {
                exit: Exit::Code(i32::from(self.fails && !looks)),
                stdout: stdout.into(),
                stderr: Vec::new(),
            })
        }
    }

    fn with<T>(docker: &Docker, body: impl FnOnce(&WorkerPorts<'_>, Snapshot) -> T) -> T {
        let files = MemoryFiles::default()
            .with("/ws/.winter/config.toml", b"")
            .with("/ws/.winter/state.toml", b"[env_index]\nalpha = 1\nbeta = 2\n")
            .with(
                "/ws/.winter/config/service-docker/config.toml",
                b"environment_compose_file = 'env.yml'\n[[service]]\nname = 'api'\nscope = 'project'\n\
                  [[service]]\nname = 'web'\nscope = 'project'\n",
            );
        let host = MemoryHost::at("/ws");
        let file = Path::new(FILE);
        host.create_dir_all(file.parent().expect("a parent"), 0o755)
            .expect("a folder");
        host.replace(file, b"").expect("a file");
        let worker = WorkerPorts {
            files: &files,
            programs: docker,
            tracer: &NoTrace,
            host: &host,
            cancelled: &|| false,
            start: Path::new("/ws"),
            env: &ProcessEnv::from_vars([]),
            log: Log::DEFAULT,
            program: "winter-workspace",
        };
        let mut diagnostics = Diagnostics {
            err: &mut Vec::new(),
            log: Log::DEFAULT,
            program: "winter-workspace",
        };
        let Outcome::Services(Update::Status(snapshot)) =
            collect::status(&worker, &mut diagnostics)
        else {
            panic!("expected service observation");
        };
        assert_eq!(snapshot.rows.len(), 4);
        body(&worker, snapshot)
    }

    fn start(data: &Snapshot, scope: &str) -> Whole {
        Whole::new(data, scope, Change::Start).unwrap_or_else(|why| panic!("{why}"))
    }

    #[test]
    fn every_service_of_the_one_environment_is_started() {
        let docker = Docker::default();
        with(&docker, |worker, data| {
            start(&data, "alpha").execute(worker).expect("started");
        });
        let made = docker.made.lock().expect("made");
        assert!(!made.is_empty());
        for line in made.iter() {
            assert!(line.contains(" up ") && !line.contains("beta"), "{line}");
        }
    }

    #[test]
    fn every_service_of_the_one_environment_is_stopped() {
        let docker = Docker::default();
        *docker.running.lock().expect("running") = true;
        with(&docker, |worker, data| {
            let stop =
                Whole::new(&data, "alpha", Change::Stop).unwrap_or_else(|why| panic!("{why}"));
            stop.execute(worker).expect("stopped");
        });
        let made = docker.made.lock().expect("made");
        assert!(!made.is_empty());
        for line in made.iter() {
            assert!(line.contains(" down") && !line.contains("beta"), "{line}");
        }
    }

    #[test]
    fn what_is_not_running_is_not_stopped() {
        with(&Docker::default(), |_, data| {
            assert_eq!(
                Whole::new(&data, "alpha", Change::Stop).err().as_deref(),
                Some("No service of alpha is running")
            );
        });
    }

    #[test]
    fn services_that_changed_since_they_were_shown_are_left_alone() {
        let docker = Docker::default();
        with(&docker, |worker, data| {
            *docker.running.lock().expect("running") = true;
            let result = start(&data, "alpha").execute(worker);
            assert!(matches!(result, Err(Failure::Changed)), "{result:?}");
        });
        assert!(docker.made.lock().expect("made").is_empty());
    }

    #[test]
    fn a_provider_that_fails_is_named() {
        let docker = Docker {
            fails: true,
            ..Docker::default()
        };
        with(&docker, |worker, data| {
            let result = start(&data, "alpha").execute(worker);
            assert!(matches!(result, Err(Failure::Provider(..))), "{result:?}");
        });
    }

    #[test]
    fn only_a_named_environment_whose_services_are_all_known_is_acted_on() {
        with(&Docker::default(), |_, mut data| {
            let why = |data: &Snapshot, scope: &str| Whole::new(data, scope, Change::Start).err();
            for scope in [WORKSPACE_SCOPE, "", "*", "alpha/api", "-x"] {
                assert_eq!(
                    why(&data, scope).as_deref(),
                    Some("Select a service of an environment"),
                    "{scope}"
                );
            }
            data.rows[1].unavailable = Some("no answer".into());
            assert_eq!(
                why(&data, "alpha").as_deref(),
                Some("alpha/web cannot be verified; act on the others one by one")
            );
            assert_eq!(why(&data, "beta"), None);
            data.rows[1].unavailable = None;
            for row in &mut data.rows {
                row.status.state = State::Running;
            }
            assert_eq!(
                why(&data, "alpha").as_deref(),
                Some("Every service of alpha is running")
            );
        });
    }
}
