//! The libproc adapter against children the test started and a real tmux server; macOS only, in the `macos` job.

use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use super::*;

/// A child the test started, killed and reaped however the test ends.
struct Owned(Child);

impl Drop for Owned {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

fn sleeping() -> Owned {
    Owned(
        Command::new("/bin/sleep")
            .arg("30")
            .stdin(Stdio::null())
            .spawn()
            .expect("sleep"),
    )
}

#[test]
fn the_interfaces_are_present_and_answer_their_declared_sizes() {
    assert_eq!(Libproc.ready(), Ok(()));
}

#[test]
fn a_child_reads_with_this_process_as_parent_and_is_listed() {
    let child = sleeping();
    let me = identity(std::process::id()).expect("me").expect("alive");
    let read = identity(child.0.id()).expect("read").expect("alive");
    assert_eq!(read.pid, child.0.id());
    assert_eq!(read.ppid, me.pid);
    assert_eq!(read.uid, me.uid);
    assert_ne!(read.unique_id, me.unique_id);
    assert!(read.start >= me.start);
    assert!(
        child_pids(me.pid)
            .expect("children")
            .contains(&child.0.id())
    );
}

#[test]
fn a_pid_that_is_gone_reads_as_none() {
    let mut child = sleeping();
    let pid = child.0.id();
    child.0.kill().expect("kill");
    child.0.wait().expect("reap");
    assert_eq!(identity(pid).expect("read"), None);
}

#[test]
fn a_stale_version_is_refused_and_the_current_one_delivers() {
    let mut child = sleeping();
    let read = identity(child.0.id()).expect("read").expect("alive");
    let stale = ProcessIdentity {
        pid_version: read.pid_version.wrapping_add(1),
        ..read
    };
    assert_eq!(
        Libproc.signal(&stale, Signal::Term),
        Ok(VersionedSent::Stale)
    );
    assert!(
        child.0.try_wait().expect("wait").is_none(),
        "the child still runs"
    );
    assert_eq!(
        Libproc.signal(&read, Signal::Term),
        Ok(VersionedSent::Delivered)
    );
    assert_eq!(child.0.wait().expect("ended").signal(), Some(libc::SIGTERM));
}

#[test]
fn exec_changes_the_version_and_keeps_the_unique_id() {
    let mut child = Owned(
        Command::new("/bin/sh")
            .args(["-c", "read _; exec /bin/sleep 30"])
            .stdin(Stdio::piped())
            .spawn()
            .expect("sh"),
    );
    let before = identity(child.0.id()).expect("read").expect("alive");
    child
        .0
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"\n")
        .expect("go");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let after = loop {
        let now = identity(child.0.id()).expect("read").expect("alive");
        if now.pid_version != before.pid_version || std::time::Instant::now() > deadline {
            break now;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_ne!(after.pid_version, before.pid_version);
    assert_eq!(after.unique_id, before.unique_id);
    assert_eq!(
        Libproc.signal(&before, Signal::Kill),
        Ok(VersionedSent::Stale)
    );
    assert_eq!(
        Libproc.signal(&after, Signal::Kill),
        Ok(VersionedSent::Delivered)
    );
    assert_eq!(child.0.wait().expect("ended").signal(), Some(libc::SIGKILL));
}

#[test]
fn a_held_file_is_listed_by_its_path() {
    let tree = winter_workspace_test_support::TempTree::new().expect("an isolated tree");
    let held = tree.root().join("held");
    std::fs::write(&held, b"").expect("file");
    let mut child = Owned(
        Command::new("/bin/sh")
            .args([
                "-c",
                "exec 3<\"$0\"; echo ready; read _",
                held.to_str().expect("utf-8"),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("sh"),
    );
    let mut line = [0u8; 6];
    std::io::Read::read_exact(child.0.stdout.as_mut().expect("stdout"), &mut line).expect("ready");
    let canonical = held.canonicalize().expect("canonical");
    let open = open_paths(child.0.id());
    drop(child);
    assert!(open.contains(&canonical), "{open:?}");
}

/// The versioned stop against a real tmux server on a private socket, with the processes the test started.
mod real_tmux {
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::super::{Libproc, identity};
    use crate::services::host::MemoryHost;
    use crate::services::tmux::versioned::terminate;

    /// A tmux server on a socket of its own, killed with its directory however the test ends.
    struct Server {
        directory: PathBuf,
        socket: PathBuf,
    }

    impl Server {
        fn start(tag: &str) -> Self {
            // A short path: a socket's name has room for about a hundred bytes.
            let directory = PathBuf::from(format!("/tmp/wv-{}-{tag}", std::process::id()));
            std::fs::create_dir_all(&directory).expect("socket directory");
            let socket = directory.join("s");
            Self { directory, socket }
        }

        fn tmux(&self, args: &[&str]) -> String {
            let output = Command::new("tmux")
                .args(["-f", "/dev/null", "-S"])
                .arg(&self.socket)
                .args(args)
                .env("SHELL", "/bin/sh")
                .output()
                .expect("tmux");
            assert!(
                output.status.success(),
                "tmux {args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        }

        fn pane(&self, target: &str) -> u32 {
            self.tmux(&["display-message", "-p", "-t", target, "#{pane_pid}"])
                .parse()
                .expect("pane pid")
        }

        fn server(&self) -> u32 {
            self.tmux(&["display-message", "-p", "#{pid}"])
                .parse()
                .expect("server pid")
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            Command::new("tmux")
                .arg("-S")
                .arg(&self.socket)
                .arg("kill-server")
                .output()
                .ok();
            std::fs::remove_dir_all(&self.directory).ok();
        }
    }

    /// The descendants of `pid` the kernel lists, waiting until at least `want` are there.
    fn descendants(pid: u32, want: usize) -> Vec<u32> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let mut found = Vec::new();
            let mut stack = vec![pid];
            while let Some(next) = stack.pop() {
                for child in super::super::child_pids(next).expect("children") {
                    if identity(child)
                        .expect("read")
                        .is_some_and(|read| read.ppid == next)
                    {
                        found.push(child);
                        stack.push(child);
                    }
                }
            }
            if found.len() >= want || Instant::now() > deadline {
                return found;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn alive(pid: u32) -> bool {
        identity(pid).expect("read").is_some()
    }

    #[test]
    fn one_pane_is_ended_and_the_other_pane_the_shells_and_another_session_stay() {
        let server = Server::start("a");
        server.tmux(&[
            "new-session",
            "-d",
            "-s",
            "alpha",
            "-x",
            "80",
            "-y",
            "24",
            "/bin/sh",
        ]);
        server.tmux(&["split-window", "-d", "-t", "alpha:0", "/bin/sh"]);
        server.tmux(&["new-session", "-d", "-s", "unrelated", "/bin/sleep 600"]);
        // One child that ends on TERM, and one that ignores it, as does the sleep it starts.
        server.tmux(&[
            "send-keys",
            "-t",
            "alpha:0.0",
            "sleep 600 & sh -c 'trap \"\" TERM; sleep 601'",
            "Enter",
        ]);
        server.tmux(&["send-keys", "-t", "alpha:0.1", "sleep 602", "Enter"]);
        let (first, second, server_pid) = (
            server.pane("alpha:0.0"),
            server.pane("alpha:0.1"),
            server.server(),
        );
        let unrelated = server.pane("unrelated:0.0");
        let first_below = descendants(first, 3);
        let second_below = descendants(second, 1);
        assert_eq!(first_below.len(), 3, "{first_below:?}");
        assert_eq!(second_below.len(), 1, "{second_below:?}");

        let host = MemoryHost::default();
        let terminated =
            terminate(&Libproc, &host, Some(server_pid), &[first]).expect("terminated");

        assert!(terminated.unsent.is_empty(), "{:?}", terminated.unsent);
        let deadline = Instant::now() + Duration::from_secs(10);
        while first_below.iter().any(|&pid| alive(pid)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            first_below.iter().all(|&pid| !alive(pid)),
            "{first_below:?}"
        );
        assert!(alive(first) && alive(second), "the pane shells stay");
        assert!(
            second_below.iter().all(|&pid| alive(pid)),
            "the other pane stays"
        );
        assert!(alive(unrelated), "another session stays");

        // A whole stop: every pane, then the session.
        terminate(&Libproc, &host, Some(server_pid), &[first, second]).expect("terminated");
        server.tmux(&["kill-session", "-t", "=alpha:"]);
        let deadline = Instant::now() + Duration::from_secs(10);
        let all = [first, second]
            .into_iter()
            .chain(second_below.iter().copied());
        let all: Vec<u32> = all.collect();
        while all.iter().any(|&pid| alive(pid)) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(all.iter().all(|&pid| !alive(pid)), "{all:?}");
        assert!(alive(unrelated), "another session stays");
    }

    #[test]
    fn a_pane_shell_from_another_server_is_refused() {
        let server = Server::start("b");
        server.tmux(&["new-session", "-d", "-s", "alpha", "/bin/sh"]);
        let pane = server.pane("alpha:0.0");
        server.tmux(&["send-keys", "-t", "alpha:0.0", "sleep 600", "Enter"]);
        let below = descendants(pane, 1);

        let host = MemoryHost::default();
        let failure =
            terminate(&Libproc, &host, Some(std::process::id()), &[pane]).expect_err("refused");

        assert!(failure.signalled_nothing());
        assert!(below.iter().all(|&pid| alive(pid)));
    }
}

#[test]
fn another_user_s_process_reads_with_its_version_and_start() {
    // `launchd` is root's, and the job never runs as root.
    let me = identity(std::process::id()).expect("me").expect("alive");
    assert_ne!(me.uid, 0, "the test needs a user that is not root");
    let launchd = identity(1).expect("read").expect("alive");
    assert_eq!(launchd.uid, 0);
    assert!(!launchd.foreign, "{launchd:?}");
    assert_ne!(launchd.unique_id, 0);
    assert!(launchd.start > 0 && launchd.start <= me.start);
}

#[test]
fn the_start_from_sysctl_is_the_start_libproc_reads() {
    let me = identity(std::process::id()).expect("me").expect("alive");
    assert_eq!(start(me.pid).expect("start"), Some(me.start));
}

#[test]
fn a_setuid_child_of_this_user_is_read_with_its_version_and_left_to_the_kernel() {
    let passwordless = Command::new("/usr/bin/sudo")
        .args(["-n", "/usr/bin/true"])
        .stdin(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    // Without a passwordless `sudo` there is no setuid child to start; the macos job has one.
    if !passwordless {
        return;
    }
    let mut child = Owned(
        Command::new("/usr/bin/sudo")
            .args(["-n", "/bin/sleep", "30"])
            .stdin(Stdio::null())
            .spawn()
            .expect("sudo"),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let read = loop {
        let read = identity(child.0.id()).expect("read").expect("alive");
        // Until `sudo` has become root, it still reads as this user's.
        if read.uid == 0 || std::time::Instant::now() > deadline {
            break read;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(read.uid, 0, "{read:?}");
    assert!(!read.foreign, "{read:?}");
    // Whether the kernel lets this user signal it is its own decision; the version alone is not refused.
    let sent = Libproc.signal(&read, Signal::Term).expect("an answer");
    assert!(
        matches!(sent, VersionedSent::Delivered | VersionedSent::NotPermitted),
        "{sent:?}"
    );
    if sent == VersionedSent::NotPermitted {
        let pid = child.0.id().to_string();
        Command::new("/usr/bin/sudo")
            .args(["-n", "/bin/kill", &pid])
            .status()
            .expect("kill");
    }
    child.0.wait().expect("ended");
}

#[test]
fn another_user_s_identifiers_read_twice_must_name_one_process() {
    let short = (300, 100, 0);
    let read = compose(short, Read::Ids(7, 1), 50, Read::Ids(7, 2)).expect("one process");
    assert_eq!(
        (
            read.pid,
            read.ppid,
            read.unique_id,
            read.pid_version,
            read.start,
            read.foreign
        ),
        (300, 100, 7, 2, 50, false),
        "the last version is kept"
    );
    // The pid went to another process between the readings, or the process ended.
    assert_eq!(compose(short, Read::Ids(7, 1), 50, Read::Ids(8, 1)), None);
    assert_eq!(compose(short, Read::Ids(7, 1), 50, Read::Gone), None);
    assert_eq!(compose(short, Read::Ids(7, 1), 50, Read::Refused), None);
    assert_eq!(compose(short, Read::Gone, 0, Read::Gone), None);
    // Refused outright: only the short reading, never signalled.
    let refused = compose(short, Read::Refused, 0, Read::Refused).expect("short");
    assert!(refused.foreign && refused.unique_id == 0, "{refused:?}");
}

#[test]
fn a_held_file_replaced_by_a_rename_is_still_listed() {
    let tree = winter_workspace_test_support::TempTree::new().expect("an isolated tree");
    let held = tree.root().join("marker");
    let replacement = tree.root().join("marker.new");
    std::fs::write(&held, b"before").expect("file");
    let canonical = held.canonicalize().expect("canonical");
    let mut child = Owned(
        Command::new("/bin/sh")
            .args([
                "-c",
                "exec 3<\"$0\"; echo ready; read _",
                held.to_str().expect("utf-8"),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("sh"),
    );
    let mut line = [0u8; 6];
    std::io::Read::read_exact(child.0.stdout.as_mut().expect("stdout"), &mut line).expect("ready");
    std::fs::write(&replacement, b"after").expect("replacement");
    std::fs::rename(&replacement, &held).expect("rename");
    let open = open_paths(child.0.id());
    drop(child);
    // What the provider's occupancy check needs: the held marker still ends with its name.
    assert!(
        open.iter().any(|path| path
            .to_string_lossy()
            .trim_end_matches(" (deleted)")
            .ends_with(
                canonical
                    .file_name()
                    .expect("name")
                    .to_str()
                    .expect("utf-8")
            )),
        "{open:?}"
    );
}
