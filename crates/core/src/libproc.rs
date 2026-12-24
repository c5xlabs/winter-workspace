//! The macOS process interfaces of libproc. Apple's `libproc.h` calls them private and subject to change, and the
//! structure carrying the unique id is declared only in a private header, so every structure is declared here,
//! every answer's size is checked before it is read, and the versioned signal is looked up when it is first used
//! rather than linked, so that a system without it reads as one where the interfaces are missing.

use std::ffi::CStr;
use std::mem::{MaybeUninit, size_of};
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::services::host::{
    NativeError, ProcessIdentity, Signal, VersionedProcesses, VersionedSent,
};

/// `PROC_PIDT_BSDINFOWITHUNIQID` of `sys/proc_info.h`.
const PROC_PIDT_BSDINFOWITHUNIQID: libc::c_int = 18;
/// `PROC_PIDFDVNODEPATHINFO` of `sys/proc_info.h`.
const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;
/// `RTLD_DEFAULT` of `dlfcn.h`.
const RTLD_DEFAULT: *mut libc::c_void = -2isize as *mut libc::c_void;

/// `struct proc_uniqidentifierinfo` of `sys/proc_info_private.h`.
#[repr(C)]
#[derive(Clone, Copy)]
struct UniqIdentifierInfo {
    p_uuid: [u8; 16],
    p_uniqueid: u64,
    p_puniqueid: u64,
    p_idversion: i32,
    p_orig_ppidversion: i32,
    p_reserve2: u64,
    p_reserve3: u64,
}

/// `struct proc_bsdinfowithuniqid`.
#[repr(C)]
#[derive(Clone, Copy)]
struct BsdInfoWithUniqId {
    pbsd: libc::proc_bsdinfo,
    p_uniqidentifier: UniqIdentifierInfo,
}

/// `struct proc_fileinfo`.
#[repr(C)]
#[derive(Clone, Copy)]
struct ProcFileInfo {
    fi_openflags: u32,
    fi_status: u32,
    fi_offset: libc::off_t,
    fi_type: i32,
    fi_guardflags: u32,
}

/// `struct vnode_fdinfowithpath`.
#[repr(C)]
#[derive(Clone, Copy)]
struct VnodeFdInfoWithPath {
    pfi: ProcFileInfo,
    pvip: libc::vnode_info_path,
}

/// `int proc_signal_with_audittoken(audit_token_t *, int)`: the kernel takes the pid from `val[5]` and delivers
/// only while that pid's version is `val[7]`, answering `ESRCH` otherwise.
type SignalWithAuditToken = unsafe extern "C" fn(*mut [u32; 8], libc::c_int) -> libc::c_int;

fn signal_with_audittoken() -> Option<SignalWithAuditToken> {
    static FOUND: OnceLock<Option<SignalWithAuditToken>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        // SAFETY: the name is a NUL-terminated string, and `RTLD_DEFAULT` searches the images already loaded.
        let symbol = unsafe { libc::dlsym(RTLD_DEFAULT, c"proc_signal_with_audittoken".as_ptr()) };
        if symbol.is_null() {
            None
        } else {
            // SAFETY: the symbol is libsystem's `proc_signal_with_audittoken`, whose signature this type states.
            Some(unsafe { std::mem::transmute::<*mut libc::c_void, SignalWithAuditToken>(symbol) })
        }
    })
}

fn errno() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

fn clear_errno() {
    // SAFETY: `__error` answers the calling thread's errno, which is always writable.
    unsafe { *libc::__error() = 0 };
}

/// The libproc interfaces of this system.
pub struct Libproc;

impl VersionedProcesses for Libproc {
    fn ready(&self) -> Result<(), NativeError> {
        if signal_with_audittoken().is_none() {
            return Err(NativeError::Missing {
                call: "proc_signal_with_audittoken",
            });
        }
        // This process is always readable, so its reading proves the structure's size, and listing its children
        // proves the listing answers.
        let me = std::process::id();
        if identity(me)?.is_none() {
            return Err(NativeError::Call {
                call: "proc_pidinfo",
                code: libc::ESRCH,
            });
        }
        child_pids(me).map(|_| ())
    }

    fn identity(&self, pid: u32) -> Result<Option<ProcessIdentity>, NativeError> {
        identity(pid)
    }

    fn children(&self, pid: u32) -> Result<Vec<u32>, NativeError> {
        child_pids(pid)
    }

    fn signal(
        &self,
        process: &ProcessIdentity,
        signal: Signal,
    ) -> Result<VersionedSent, NativeError> {
        let send = signal_with_audittoken().ok_or(NativeError::Missing {
            call: "proc_signal_with_audittoken",
        })?;
        let number = match signal {
            Signal::Probe => 0,
            Signal::Term => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        let mut token = [0u32; 8];
        token[5] = process.pid;
        token[7] = process.pid_version;
        // SAFETY: the token is a writable `audit_token_t` that outlives the call.
        let answer = unsafe { send(&raw mut token, number) };
        if answer == 0 {
            return Ok(VersionedSent::Delivered);
        }
        // The wrapper answers -1 and sets errno; read an answered errno too, should it ever return one.
        let code = if answer > 0 { answer } else { errno() };
        match code {
            libc::ESRCH => Ok(VersionedSent::Stale),
            libc::EPERM => Ok(VersionedSent::NotPermitted),
            code => Err(NativeError::Call {
                call: "proc_signal_with_audittoken",
                code,
            }),
        }
    }
}

/// The identity of `pid`, or `None` when it is gone.
pub fn identity(pid: u32) -> Result<Option<ProcessIdentity>, NativeError> {
    let mut info = MaybeUninit::<BsdInfoWithUniqId>::zeroed();
    let expected = size_of::<BsdInfoWithUniqId>();
    // SAFETY: the buffer is writable for `expected` bytes, and the kernel writes at most that many.
    let got = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            PROC_PIDT_BSDINFOWITHUNIQID,
            0,
            info.as_mut_ptr().cast(),
            expected as libc::c_int,
        )
    };
    if got <= 0 {
        return match errno() {
            // A process that is gone, or a zombie libproc no longer describes.
            libc::ESRCH | 0 => Ok(None),
            // The kernel describes another user's process only in short.
            libc::EPERM => foreign(pid),
            code => Err(NativeError::Call {
                call: "proc_pidinfo",
                code,
            }),
        };
    }
    if got as usize != expected {
        return Err(NativeError::Size {
            call: "proc_pidinfo",
            got: got as usize,
            expected,
        });
    }
    // SAFETY: the kernel filled all `expected` bytes, and any bit pattern is valid for these integer fields.
    let info = unsafe { info.assume_init() };
    Ok(Some(ProcessIdentity {
        pid: info.pbsd.pbi_pid,
        ppid: info.pbsd.pbi_ppid,
        uid: info.pbsd.pbi_uid,
        start: info.pbsd.pbi_start_tvsec,
        unique_id: info.p_uniqidentifier.p_uniqueid,
        pid_version: info.p_uniqidentifier.p_idversion as u32,
        foreign: false,
    }))
}

/// The short reading of another user's `pid`, or `None` when it is gone.
fn foreign(pid: u32) -> Result<Option<ProcessIdentity>, NativeError> {
    let mut info = MaybeUninit::<libc::proc_bsdshortinfo>::zeroed();
    let expected = size_of::<libc::proc_bsdshortinfo>();
    // SAFETY: the buffer is writable for `expected` bytes, and the kernel writes at most that many.
    let got = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDT_SHORTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            expected as libc::c_int,
        )
    };
    if got <= 0 {
        return match errno() {
            libc::ESRCH | 0 => Ok(None),
            code => Err(NativeError::Call {
                call: "proc_pidinfo",
                code,
            }),
        };
    }
    if got as usize != expected {
        return Err(NativeError::Size {
            call: "proc_pidinfo",
            got: got as usize,
            expected,
        });
    }
    // SAFETY: the kernel filled all `expected` bytes, and any bit pattern is valid for these integer fields.
    let info = unsafe { info.assume_init() };
    Ok(Some(ProcessIdentity {
        pid: info.pbsi_pid,
        ppid: info.pbsi_ppid,
        uid: info.pbsi_uid,
        start: 0,
        unique_id: 0,
        pid_version: 0,
        foreign: true,
    }))
}

/// The pids the kernel lists as children of `pid`.
pub fn child_pids(pid: u32) -> Result<Vec<u32>, NativeError> {
    let mut capacity = 64usize;
    loop {
        let mut pids = vec![0 as libc::pid_t; capacity];
        let bytes = (capacity * size_of::<libc::pid_t>()) as libc::c_int;
        clear_errno();
        // SAFETY: the buffer is writable for `bytes` bytes.
        let got = unsafe {
            libc::proc_listchildpids(pid as libc::pid_t, pids.as_mut_ptr().cast(), bytes)
        };
        // libproc answers a failed listing with 0 and errno set, which no listing of no children sets.
        if got < 0 || (got == 0 && errno() != 0) {
            return Err(NativeError::Call {
                call: "proc_listchildpids",
                code: errno(),
            });
        }
        // libproc answers this call with a count of pids, not of bytes.
        let count = got as usize;
        if count > capacity {
            return Err(NativeError::Size {
                call: "proc_listchildpids",
                got: count,
                expected: capacity,
            });
        }
        if count < capacity {
            pids.truncate(count);
            return Ok(pids
                .into_iter()
                .filter(|&child| child > 0)
                .map(|child| child as u32)
                .collect());
        }
        capacity *= 2;
    }
}

/// The paths of the vnodes `pid` holds open; none for a process that cannot be read.
pub fn open_paths(pid: u32) -> Vec<PathBuf> {
    let entry = size_of::<libc::proc_fdinfo>();
    // SAFETY: a null buffer asks only for the size the list needs.
    let needed = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDLISTFDS,
            0,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return Vec::new();
    }
    // Room for descriptors opened between the two calls.
    let capacity = needed as usize / entry + 16;
    let mut fds: Vec<libc::proc_fdinfo> = Vec::with_capacity(capacity);
    let bytes = (capacity * entry) as libc::c_int;
    // SAFETY: the buffer is writable for `bytes` bytes, and the kernel writes at most that many.
    let got = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr().cast(),
            bytes,
        )
    };
    if got <= 0 || !(got as usize).is_multiple_of(entry) || got as usize > capacity * entry {
        return Vec::new();
    }
    // SAFETY: the kernel wrote `got` bytes, a whole number of entries within the capacity.
    unsafe { fds.set_len(got as usize / entry) };
    fds.iter()
        .filter(|fd| fd.proc_fdtype == libc::PROX_FDTYPE_VNODE as u32)
        .filter_map(|fd| vnode_path(pid, fd.proc_fd))
        .collect()
}

fn vnode_path(pid: u32, fd: i32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut info = MaybeUninit::<VnodeFdInfoWithPath>::zeroed();
    let expected = size_of::<VnodeFdInfoWithPath>();
    // SAFETY: the buffer is writable for `expected` bytes, and the kernel writes at most that many.
    let got = unsafe {
        libc::proc_pidfdinfo(
            pid as libc::c_int,
            fd,
            PROC_PIDFDVNODEPATHINFO,
            info.as_mut_ptr().cast(),
            expected as libc::c_int,
        )
    };
    if got as usize != expected {
        return None;
    }
    // SAFETY: the kernel filled all `expected` bytes; the path is a C array of 1024 bytes in one allocation.
    let info = unsafe { info.assume_init() };
    let raw: &[u8; 1024] = unsafe { &*(&raw const info.pvip.vip_path).cast() };
    let path = CStr::from_bytes_until_nul(raw).ok()?;
    let path = std::ffi::OsStr::from_bytes(path.to_bytes());
    (!path.is_empty()).then(|| PathBuf::from(path))
}

#[cfg(test)]
mod tests {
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
        let directory = std::env::temp_dir().join(format!("winter-libproc-{}", std::process::id()));
        std::fs::create_dir_all(&directory).expect("dir");
        let held = directory.join("held");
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
        std::io::Read::read_exact(child.0.stdout.as_mut().expect("stdout"), &mut line)
            .expect("ready");
        let canonical = held.canonicalize().expect("canonical");
        let open = open_paths(child.0.id());
        drop(child);
        std::fs::remove_dir_all(&directory).ok();
        assert!(open.contains(&canonical), "{open:?}");
    }
}

/// The versioned stop against a real tmux server on a private socket, with the processes the test started.
#[cfg(test)]
mod real_tmux {
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::{Libproc, identity};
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
                for child in super::child_pids(next).expect("children") {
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
