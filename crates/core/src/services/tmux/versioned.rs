//! Termination of a pane's descendants on a kernel that versions pids (macOS). A process is signalled only
//! by the version read while walking down from a pane shell whose parent is the session's tmux server, so a pid
//! reused between the walk and the signal is never reached.

use std::collections::{BTreeMap, BTreeSet};

use super::processes::{GRACE, Terminated, TerminationFailure};
use crate::services::host::{
    NativeError, ProcessIdentity, ProviderHost, Signal, SignalError, VersionedProcesses,
    VersionedSent,
};

/// How many parents a re-read may climb to find its root again; a deeper chain reads as not below it.
const MAX_DEPTH: usize = 4096;

/// One process the walk proved below `root`.
#[derive(Debug, Clone, Copy)]
struct Found {
    process: ProcessIdentity,
    root: ProcessIdentity,
}

/// Ends every descendant of each pane shell of `roots`, never a root: `TERM` to what the first walk proves,
/// [`GRACE`], then `KILL` to what a second walk proves. `server` is the pid of the tmux server that named the
/// roots. A root whose parent is not `server` fails the call before anything is signalled, and so does an
/// interface that is missing or answers an unexpected size.
pub(crate) fn terminate(
    native: &dyn VersionedProcesses,
    host: &dyn ProviderHost,
    server: Option<u32>,
    roots: &[u32],
) -> Result<Terminated, TerminationFailure> {
    native.ready().map_err(TerminationFailure::Native)?;
    let server = server.ok_or(TerminationFailure::Unproven(
        "tmux did not name its server's pid",
    ))?;
    let (pinned, found) = walk(native, server, roots, None).map_err(|failure| match failure {
        Walk::Native(error) => TerminationFailure::Native(error),
        Walk::Unproven(why) => TerminationFailure::Unproven(why),
    })?;
    let mut unsent = Vec::new();
    send_all(native, &found, Signal::Term, &mut unsent);
    host.sleep(GRACE);
    // Something has been signalled, so a failure now is one of inspection: nothing is known to be stopped. Only the
    // roots the first walk read are walked again, each while it is still the same process.
    let (_, found) = walk(native, server, roots, Some(&pinned)).map_err(|failure| {
        TerminationFailure::Inspection(super::processes::ProcessError::Native(match failure {
            Walk::Native(error) => error.to_string(),
            Walk::Unproven(why) => why.to_owned(),
        }))
    })?;
    send_all(native, &found, Signal::Kill, &mut unsent);
    Ok(Terminated { unsent })
}

enum Walk {
    Native(NativeError),
    Unproven(&'static str),
}

impl From<NativeError> for Walk {
    fn from(error: NativeError) -> Self {
        Self::Native(error)
    }
}

/// The roots that were read, and the proven descendants of every root, depth first, each child before its
/// parent and each process once. With `pinned`, a root is walked only while it has the unique id read for it.
fn walk(
    native: &dyn VersionedProcesses,
    server: u32,
    roots: &[u32],
    pinned: Option<&BTreeMap<u32, u64>>,
) -> Result<(BTreeMap<u32, u64>, Vec<Found>), Walk> {
    let mut read = BTreeMap::new();
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for &pid in roots {
        let Some(root) = native.identity(pid)? else {
            // The pane's shell is gone, and with it every process that was proven below it.
            continue;
        };
        if pinned.is_some_and(|pinned| pinned.get(&pid) != Some(&root.unique_id)) {
            // The pane's shell ended during the grace, and its pid now names another process, wherever it runs.
            continue;
        }
        if root.ppid != server || root.foreign {
            return Err(Walk::Unproven(
                "a pane's shell is not a child of the session's tmux server",
            ));
        }
        read.insert(pid, root.unique_id);
        seen.insert(root.unique_id);
        // The processes from the root down to the one being walked, each with its proven children still to walk.
        let mut path = vec![(root, children(native, &root)?.into_iter())];
        while let Some((process, children_left)) = path.last_mut() {
            let process = *process;
            match children_left.next() {
                // Another user's process is reported, never walked: its parent cannot be proven unchanged.
                Some(child) if child.foreign => found.push(Found {
                    process: child,
                    root,
                }),
                Some(child) if seen.insert(child.unique_id) => {
                    let below = children(native, &child)?;
                    path.push((child, below.into_iter()));
                }
                Some(_) => {}
                None => {
                    path.pop();
                    if !path.is_empty() {
                        found.push(Found { process, root });
                    }
                }
            }
        }
    }
    Ok((read, found))
}

/// The children of `parent` the kernel lists, each kept only if it names `parent` as its parent and `parent`
/// still carries the same unique id after the children were read.
fn children(
    native: &dyn VersionedProcesses,
    parent: &ProcessIdentity,
) -> Result<Vec<ProcessIdentity>, NativeError> {
    let mut kept = Vec::new();
    for pid in native.children(parent.pid)? {
        if let Some(child) = native.identity(pid)?
            && child.ppid == parent.pid
        {
            kept.push(child);
        }
    }
    match native.identity(parent.pid)? {
        Some(now) if now.unique_id == parent.unique_id => Ok(kept),
        // The parent ended, and its pid may now be another's: what was listed is not proven below it.
        _ => Ok(Vec::new()),
    }
}

fn send_all(
    native: &dyn VersionedProcesses,
    found: &[Found],
    signal: Signal,
    unsent: &mut Vec<(u32, Signal, SignalError)>,
) {
    for one in found {
        if let Err(error) = send(native, one, signal) {
            unsent.push((one.process.pid, signal, error));
        }
    }
}

/// Sends `signal` to the version found. A stale version is read again once: a process that called `exec` keeps
/// its unique id, and is sent the signal by its new version while it is still below the same root.
fn send(native: &dyn VersionedProcesses, found: &Found, signal: Signal) -> Result<(), SignalError> {
    if found.process.foreign {
        return Err(SignalError::NotPermitted);
    }
    let answer = match native.signal(&found.process, signal) {
        Ok(VersionedSent::Stale) => match reread(native, found) {
            Ok(Some(current)) => native.signal(&current, signal),
            Ok(None) => return Ok(()),
            Err(error) => Err(error),
        },
        answer => answer,
    };
    match answer {
        Ok(VersionedSent::Delivered | VersionedSent::Stale) => Ok(()),
        Ok(VersionedSent::NotPermitted) => Err(SignalError::NotPermitted),
        Err(error) => Err(SignalError::Other(std::io::Error::other(error.to_string()))),
    }
}

/// The current identity of the found process, when it is the same process and still below its root.
fn reread(
    native: &dyn VersionedProcesses,
    found: &Found,
) -> Result<Option<ProcessIdentity>, NativeError> {
    let Some(current) = native.identity(found.process.pid)? else {
        return Ok(None);
    };
    if current.foreign || current.unique_id != found.process.unique_id {
        return Ok(None);
    }
    let mut parent = current.ppid;
    for _ in 0..MAX_DEPTH {
        let Some(above) = native.identity(parent)? else {
            return Ok(None);
        };
        if above.pid == found.root.pid {
            return Ok((above.unique_id == found.root.unique_id).then_some(current));
        }
        if above.ppid == above.pid || above.ppid == 0 {
            return Ok(None);
        }
        parent = above.ppid;
    }
    Ok(None)
}

/// A scripted kernel that versions pids, shared by the provider's tests.
#[cfg(test)]
pub(crate) mod fake {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Arc, Mutex};

    use crate::services::host::{
        NativeError, ProcessIdentity, Signal, VersionedProcesses, VersionedSent,
    };

    type Hook = Box<dyn FnMut(&mut State) + Send>;

    /// The processes of the kernel and what was sent to them.
    pub(crate) struct State {
        pub(crate) processes: BTreeMap<u32, ProcessIdentity>,
        /// What `children` lists for a pid, in place of the processes that name it as their parent.
        pub(crate) listed: BTreeMap<u32, Vec<u32>>,
        pub(crate) ready: Result<(), NativeError>,
        /// Each delivered signal: the pid, its version, and the signal.
        pub(crate) delivered: Vec<(u32, u32, Signal)>,
        /// Each signal refused for a stale version.
        pub(crate) stale: Vec<(u32, u32, Signal)>,
        /// The unique ids of processes that survive `TERM`.
        pub(crate) ignores_term: BTreeSet<u64>,
        /// Run once, before the first signal is looked at.
        pub(crate) before_signal: Option<Hook>,
        /// Run after each listing of the children of the pid it is keyed by.
        pub(crate) after_children: BTreeMap<u32, Hook>,
        /// Answered to every listing of children once set.
        pub(crate) unlisted: Option<NativeError>,
        next_unique: u64,
    }

    impl Default for State {
        fn default() -> Self {
            Self {
                processes: BTreeMap::new(),
                listed: BTreeMap::new(),
                ready: Ok(()),
                delivered: Vec::new(),
                stale: Vec::new(),
                ignores_term: BTreeSet::new(),
                before_signal: None,
                after_children: BTreeMap::new(),
                unlisted: None,
                next_unique: 1000,
            }
        }
    }

    impl State {
        /// Starts `pid` below `ppid`, with a new unique id and version 1; answers its unique id.
        pub(crate) fn spawn(&mut self, pid: u32, ppid: u32) -> u64 {
            self.next_unique += 1;
            let unique_id = self.next_unique;
            self.processes.insert(
                pid,
                ProcessIdentity {
                    pid,
                    ppid,
                    uid: 501,
                    start: 0,
                    unique_id,
                    pid_version: 1,
                    foreign: false,
                },
            );
            unique_id
        }

        /// Starts `pid` below `ppid` as another user's, which reads only in short.
        pub(crate) fn spawn_foreign(&mut self, pid: u32, ppid: u32) {
            self.processes.insert(
                pid,
                ProcessIdentity {
                    pid,
                    ppid,
                    uid: 0,
                    start: 0,
                    unique_id: 0,
                    pid_version: 0,
                    foreign: true,
                },
            );
        }

        /// `pid` calls `exec`: same process, next version.
        pub(crate) fn exec(&mut self, pid: u32) {
            let process = self.processes.get_mut(&pid).expect("a process");
            process.pid_version += 1;
        }

        /// `pid` ends: its children are adopted by `launchd`.
        pub(crate) fn end(&mut self, pid: u32) {
            self.processes.remove(&pid);
            for process in self.processes.values_mut() {
                if process.ppid == pid {
                    process.ppid = 1;
                }
            }
        }

        /// Every pid still running.
        pub(crate) fn running(&self) -> Vec<u32> {
            self.processes.keys().copied().collect()
        }
    }

    #[derive(Default, Clone)]
    pub(crate) struct Kernel(pub(crate) Arc<Mutex<State>>);

    impl Kernel {
        pub(crate) fn with(&self, change: impl FnOnce(&mut State)) {
            change(&mut self.0.lock().expect("kernel"));
        }

        pub(crate) fn state(&self) -> std::sync::MutexGuard<'_, State> {
            self.0.lock().expect("kernel")
        }
    }

    impl VersionedProcesses for Kernel {
        fn ready(&self) -> Result<(), NativeError> {
            self.state().ready.clone()
        }

        fn identity(&self, pid: u32) -> Result<Option<ProcessIdentity>, NativeError> {
            Ok(self.state().processes.get(&pid).copied())
        }

        fn children(&self, pid: u32) -> Result<Vec<u32>, NativeError> {
            let mut state = self.state();
            if let Some(error) = state.unlisted.clone() {
                return Err(error);
            }
            let listed = match state.listed.get(&pid) {
                Some(listed) => listed.clone(),
                None => state
                    .processes
                    .values()
                    .filter(|process| process.ppid == pid)
                    .map(|process| process.pid)
                    .collect(),
            };
            if let Some(mut hook) = state.after_children.remove(&pid) {
                hook(&mut state);
            }
            Ok(listed)
        }

        fn signal(
            &self,
            process: &ProcessIdentity,
            signal: Signal,
        ) -> Result<VersionedSent, NativeError> {
            let mut state = self.state();
            assert!(
                !process.foreign,
                "another user's process is never signalled"
            );
            if let Some(mut hook) = state.before_signal.take() {
                hook(&mut state);
            }
            let current = state.processes.get(&process.pid).copied();
            match current {
                Some(current) if current.pid_version == process.pid_version => {
                    state
                        .delivered
                        .push((process.pid, process.pid_version, signal));
                    let survives =
                        signal == Signal::Term && state.ignores_term.contains(&current.unique_id);
                    if !survives {
                        state.end(process.pid);
                    }
                    Ok(VersionedSent::Delivered)
                }
                _ => {
                    state.stale.push((process.pid, process.pid_version, signal));
                    Ok(VersionedSent::Stale)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::fake::Kernel;
    use super::*;
    use crate::services::host::MemoryHost;

    const SERVER: u32 = 50;
    const SHELL: u32 = 100;
    const OTHER_SHELL: u32 = 200;

    /// The server, two pane shells, and below the first a child with a grandchild; below the second one child.
    fn sample() -> Kernel {
        let kernel = Kernel::default();
        kernel.with(|state| {
            state.spawn(SERVER, 1);
            state.spawn(SHELL, SERVER);
            state.spawn(101, SHELL);
            state.spawn(102, 101);
            state.spawn(OTHER_SHELL, SERVER);
            state.spawn(201, OTHER_SHELL);
        });
        kernel
    }

    fn delivered(kernel: &Kernel) -> Vec<(u32, Signal)> {
        kernel
            .state()
            .delivered
            .iter()
            .map(|&(pid, _, signal)| (pid, signal))
            .collect()
    }

    #[test]
    fn one_pane_is_ended_deepest_first_and_the_shells_and_the_other_pane_stay() {
        let kernel = sample();
        let host = MemoryHost::default();

        let terminated = terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        assert!(terminated.unsent.is_empty());
        assert_eq!(
            delivered(&kernel),
            [(102, Signal::Term), (101, Signal::Term)]
        );
        assert_eq!(kernel.state().running(), [SERVER, SHELL, OTHER_SHELL, 201]);
        assert_eq!(host.monotonic(), GRACE);
    }

    #[test]
    fn a_child_that_ignores_term_is_killed_after_the_grace() {
        let kernel = sample();
        kernel.with(|state| {
            let unique = state.processes[&101].unique_id;
            state.ignores_term.insert(unique);
        });
        let host = MemoryHost::default();
        let slept = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (seen, record) = (kernel.clone(), slept.clone());
        host.set_on_sleep(move || record.lock().expect("slept").push(delivered(&seen).len()));

        terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        assert_eq!(
            delivered(&kernel),
            [
                (102, Signal::Term),
                (101, Signal::Term),
                (101, Signal::Kill)
            ]
        );
        assert_eq!(
            *slept.lock().expect("slept"),
            [2],
            "the KILL came after the grace"
        );
        assert_eq!(host.monotonic(), Duration::from_secs(1));
    }

    #[test]
    fn a_child_that_calls_exec_after_the_walk_is_sent_by_its_new_version() {
        let kernel = sample();
        kernel.with(|state| state.before_signal = Some(Box::new(|state| state.exec(102))));
        let host = MemoryHost::default();

        terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        let state = kernel.state();
        assert_eq!(state.stale, [(102, 1, Signal::Term)]);
        assert_eq!(state.delivered[0], (102, 2, Signal::Term));
        assert!(!state.processes.contains_key(&102));
    }

    #[test]
    fn a_pid_reused_by_another_process_after_the_walk_is_never_signalled() {
        let kernel = sample();
        kernel.with(|state| {
            state.before_signal = Some(Box::new(|state| {
                // 102 ends and its pid goes to an unrelated process of the same parent.
                state.end(102);
                state.spawn(102, 101);
                state.processes.get_mut(&102).expect("102").pid_version = 2;
            }))
        });
        let host = MemoryHost::default();

        terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        let state = kernel.state();
        assert_eq!(state.stale, [(102, 1, Signal::Term)]);
        assert!(!state.delivered.iter().any(|&(pid, ..)| pid == 102));
        // The new 102 was adopted when 101 ended, so no later walk finds it below the pane.
        assert_eq!(state.processes[&102].ppid, 1);
    }

    #[test]
    fn a_process_that_exec_s_and_leaves_its_root_is_not_sent_again() {
        let kernel = sample();
        kernel.with(|state| {
            state.before_signal = Some(Box::new(|state| {
                state.exec(102);
                state.processes.get_mut(&102).expect("102").ppid = 1;
            }))
        });
        let host = MemoryHost::default();

        terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        let state = kernel.state();
        assert!(!state.delivered.iter().any(|&(pid, ..)| pid == 102));
        assert!(
            state.processes.contains_key(&102),
            "adopted by launchd, as on Linux"
        );
    }

    #[test]
    fn a_listed_child_whose_parent_is_another_is_not_signalled() {
        let kernel = sample();
        kernel.with(|state| {
            state.spawn(300, 1);
            state.listed.insert(SHELL, vec![101, 300, 201]);
        });
        let host = MemoryHost::default();

        terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        let signalled: Vec<u32> = delivered(&kernel).into_iter().map(|(pid, _)| pid).collect();
        assert_eq!(signalled, [102, 101]);
    }

    #[test]
    fn children_listed_while_their_parent_was_replaced_are_not_signalled() {
        let kernel = sample();
        kernel.with(|state| {
            state.after_children.insert(
                101,
                Box::new(|state| {
                    // 101 ends after its children were listed, and its pid is reused below the pane.
                    state.processes.remove(&101);
                    state.spawn(101, SHELL);
                }),
            );
        });
        let host = MemoryHost::default();

        terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        let state = kernel.state();
        assert!(
            !state
                .delivered
                .iter()
                .any(|&(pid, _, signal)| pid == 102 && signal == Signal::Term),
            "102 was listed below a 101 that had ended"
        );
    }

    #[test]
    fn a_root_that_is_not_a_child_of_the_server_signals_nothing() {
        let kernel = sample();
        kernel.with(|state| state.processes.get_mut(&OTHER_SHELL).expect("shell").ppid = 1);
        let host = MemoryHost::default();

        let failure =
            terminate(&kernel, &host, Some(SERVER), &[SHELL, OTHER_SHELL]).expect_err("unproven");

        assert!(matches!(failure, TerminationFailure::Unproven(_)));
        assert!(failure.signalled_nothing());
        assert!(delivered(&kernel).is_empty());
        assert_eq!(host.monotonic(), Duration::ZERO);
    }

    #[test]
    fn a_server_tmux_did_not_name_signals_nothing() {
        let kernel = sample();
        let host = MemoryHost::default();

        let failure = terminate(&kernel, &host, None, &[SHELL]).expect_err("unproven");

        assert!(matches!(failure, TerminationFailure::Unproven(_)));
        assert!(delivered(&kernel).is_empty());
    }

    #[test]
    fn a_missing_call_or_an_unexpected_size_signals_nothing() {
        for error in [
            NativeError::Missing {
                call: "proc_signal_with_audittoken",
            },
            NativeError::Size {
                call: "proc_pidinfo",
                got: 136,
                expected: 192,
            },
        ] {
            let kernel = sample();
            kernel.with(|state| state.ready = Err(error.clone()));
            let host = MemoryHost::default();

            let failure = terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect_err("native");

            assert_eq!(failure, TerminationFailure::Native(error));
            assert!(failure.signalled_nothing());
            assert!(delivered(&kernel).is_empty());
            assert_eq!(host.monotonic(), Duration::ZERO);
        }
    }

    #[test]
    fn a_pane_shell_that_is_gone_is_skipped() {
        let kernel = sample();
        kernel.with(|state| state.end(SHELL));
        let host = MemoryHost::default();

        let terminated = terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        assert!(terminated.unsent.is_empty());
        assert!(delivered(&kernel).is_empty());
    }

    #[test]
    fn another_user_s_child_is_a_warning_and_never_signalled_or_walked() {
        let kernel = sample();
        kernel.with(|state| {
            state.spawn_foreign(103, SHELL);
            state.spawn(104, 103);
        });
        let host = MemoryHost::default();

        let terminated = terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        assert!(matches!(
            terminated.unsent[..],
            [
                (103, Signal::Term, SignalError::NotPermitted),
                (103, Signal::Kill, SignalError::NotPermitted),
            ]
        ));
        assert!(
            !delivered(&kernel)
                .iter()
                .any(|&(pid, _)| pid == 103 || pid == 104)
        );
        assert!(kernel.state().processes.contains_key(&104));
    }

    #[test]
    fn a_child_listing_that_fails_signals_nothing() {
        let kernel = sample();
        let error = NativeError::Call {
            call: "proc_listchildpids",
            code: 12,
        };
        kernel.with(|state| state.unlisted = Some(error.clone()));
        let host = MemoryHost::default();

        let failure = terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect_err("unlisted");

        assert_eq!(failure, TerminationFailure::Native(error));
        assert!(delivered(&kernel).is_empty());
    }

    #[test]
    fn a_failure_of_the_second_walk_is_an_inspection_failure() {
        let kernel = sample();
        let host = MemoryHost::default();
        let breaking = kernel.clone();
        host.set_on_sleep(move || {
            breaking.with(|state| {
                state.unlisted = Some(NativeError::Call {
                    call: "proc_listchildpids",
                    code: 12,
                })
            })
        });

        let failure = terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect_err("unlisted");

        assert!(matches!(failure, TerminationFailure::Inspection(_)));
        assert!(!failure.signalled_nothing());
        assert_eq!(
            delivered(&kernel),
            [(102, Signal::Term), (101, Signal::Term)]
        );
    }

    #[test]
    fn a_pane_shell_whose_pid_is_reused_during_the_grace_is_not_walked_again() {
        let kernel = sample();
        kernel.with(|state| {
            let unique = state.processes[&101].unique_id;
            state.ignores_term.insert(unique);
        });
        let host = MemoryHost::default();
        let replacing = kernel.clone();
        host.set_on_sleep(move || {
            replacing.with(|state| {
                // The pane shell ends, and another pane of the server takes its pid, with a child of its own.
                state.processes.remove(&SHELL);
                state.processes.get_mut(&101).expect("101").ppid = 1;
                state.spawn(SHELL, SERVER);
                state.spawn(105, SHELL);
            })
        });

        terminate(&kernel, &host, Some(SERVER), &[SHELL]).expect("terminated");

        assert_eq!(
            delivered(&kernel),
            [(102, Signal::Term), (101, Signal::Term)]
        );
        assert!(kernel.state().processes.contains_key(&105));
    }

    #[test]
    fn a_pane_shell_pid_reused_outside_the_server_during_the_grace_does_not_stop_the_kill_pass() {
        let kernel = sample();
        kernel.with(|state| {
            let unique = state.processes[&201].unique_id;
            state.ignores_term.insert(unique);
        });
        let host = MemoryHost::default();
        let replacing = kernel.clone();
        host.set_on_sleep(move || {
            replacing.with(|state| {
                // The first pane's shell ends, and a process outside the server takes its pid.
                state.processes.remove(&SHELL);
                state.spawn(SHELL, 1);
            })
        });

        terminate(&kernel, &host, Some(SERVER), &[SHELL, OTHER_SHELL]).expect("terminated");

        assert!(
            delivered(&kernel).contains(&(201, Signal::Kill)),
            "{:?}",
            delivered(&kernel)
        );
    }

    #[test]
    fn a_signal_the_kernel_refuses_or_fails_is_kept_and_the_rest_are_sent() {
        struct Refusing(Kernel);
        impl VersionedProcesses for Refusing {
            fn ready(&self) -> Result<(), NativeError> {
                self.0.ready()
            }
            fn identity(&self, pid: u32) -> Result<Option<ProcessIdentity>, NativeError> {
                self.0.identity(pid)
            }
            fn children(&self, pid: u32) -> Result<Vec<u32>, NativeError> {
                self.0.children(pid)
            }
            fn signal(
                &self,
                process: &ProcessIdentity,
                signal: Signal,
            ) -> Result<VersionedSent, NativeError> {
                match process.pid {
                    102 => Ok(VersionedSent::NotPermitted),
                    101 if signal == Signal::Term => Err(NativeError::Call {
                        call: "proc_signal_with_audittoken",
                        code: 22,
                    }),
                    _ => self.0.signal(process, signal),
                }
            }
        }
        let kernel = sample();
        let host = MemoryHost::default();

        let terminated = terminate(&Refusing(kernel.clone()), &host, Some(SERVER), &[SHELL])
            .expect("terminated");

        assert!(matches!(
            terminated.unsent[..],
            [
                (102, Signal::Term, SignalError::NotPermitted),
                (101, Signal::Term, SignalError::Other(_)),
                (102, Signal::Kill, SignalError::NotPermitted),
            ]
        ));
        assert_eq!(delivered(&kernel), [(101, Signal::Kill)]);
    }

    #[test]
    fn the_host_s_versioned_interfaces_are_used_on_macos_only() {
        use super::super::processes::{ProcessError, ProcessTable, terminate as dispatch};

        struct Unread;
        impl ProcessTable for Unread {
            fn children(&self, _: u32) -> Result<Vec<u32>, ProcessError> {
                Ok(Vec::new())
            }
            fn elapsed(&self, _: u32) -> Result<Option<u64>, ProcessError> {
                Ok(None)
            }
        }
        let kernel = sample();
        let host = MemoryHost {
            versioned: Some(Box::new(kernel.clone())),
            ..MemoryHost::default()
        };
        host.state.lock().expect("state").os = "macos";

        dispatch(&Unread, &host, Some(SERVER), &[SHELL]).expect("terminated");

        assert_eq!(
            delivered(&kernel),
            [(102, Signal::Term), (101, Signal::Term)]
        );
        assert!(
            host.state.lock().expect("state").signals.is_empty(),
            "no plain kill"
        );
    }
}
