#![allow(dead_code)]
//! The macOS process interfaces of libproc that the tmux provider reads and signals through. Apple declares them
//! private, so each structure is declared here and every answer's size is checked before it is read.

use std::io;
use std::mem::size_of;

/// `PROC_PIDT_BSDINFOWITHUNIQID` of `sys/proc_info.h`.
const PROC_PIDT_BSDINFOWITHUNIQID: libc::c_int = 18;

/// `struct proc_uniqidentifierinfo` of the private `sys/proc_info_private.h`.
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

unsafe extern "C" {
    /// Sends `sig` to the process the token names, only while its pid version is still `val[7]`.
    fn proc_signal_with_audittoken(token: *mut [u32; 8], sig: libc::c_int) -> libc::c_int;
}

/// One reading of a live process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub ppid: u32,
    pub uid: u32,
    /// Seconds since the epoch at which the process started.
    pub start: u64,
    pub unique_id: u64,
    pub pid_version: i32,
}

/// Why a native call is not to be trusted.
#[derive(Debug, thiserror::Error)]
pub enum NativeError {
    #[error("{call} answered {got} bytes where {expected} were expected")]
    Size {
        call: &'static str,
        got: usize,
        expected: usize,
    },
    #[error("{call} failed: {source}")]
    Call {
        call: &'static str,
        #[source]
        source: io::Error,
    },
}

/// The identity of `pid`, or `None` when it is gone.
pub fn identity(pid: u32) -> Result<Option<Identity>, NativeError> {
    let mut info = std::mem::MaybeUninit::<BsdInfoWithUniqId>::zeroed();
    let expected = size_of::<BsdInfoWithUniqId>();
    // SAFETY: the buffer is writable for `expected` bytes and the kernel writes at most that many.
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
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(libc::ESRCH) | Some(0) => Ok(None),
            _ => Err(NativeError::Call {
                call: "proc_pidinfo",
                source: error,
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
    // SAFETY: the kernel filled all `expected` bytes, and every bit pattern is valid for these plain fields.
    let info = unsafe { info.assume_init() };
    Ok(Some(Identity {
        pid: info.pbsd.pbi_pid,
        ppid: info.pbsd.pbi_ppid,
        uid: info.pbsd.pbi_uid,
        start: info.pbsd.pbi_start_tvsec,
        unique_id: info.p_uniqidentifier.p_uniqueid,
        pid_version: info.p_uniqidentifier.p_idversion,
    }))
}

/// The pids the kernel lists as children of `pid`.
pub fn child_pids(pid: u32) -> Result<Vec<u32>, NativeError> {
    let mut capacity = 64usize;
    loop {
        let mut pids = vec![0 as libc::pid_t; capacity];
        let bytes = (capacity * size_of::<libc::pid_t>()) as libc::c_int;
        // SAFETY: the buffer is writable for `bytes` bytes.
        let got = unsafe { libc::proc_listchildpids(pid as libc::pid_t, pids.as_mut_ptr().cast(), bytes) };
        if got < 0 {
            return Err(NativeError::Call {
                call: "proc_listchildpids",
                source: io::Error::last_os_error(),
            });
        }
        // libproc answers a count of pids for this call.
        let count = got as usize;
        if count < capacity {
            pids.truncate(count);
            return Ok(pids.into_iter().filter(|&p| p > 0).map(|p| p as u32).collect());
        }
        capacity *= 2;
    }
}

/// What a versioned signal did.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    Delivered,
    /// The pid is gone or now names a process of another version.
    Stale,
    NotPermitted,
}

/// Sends `sig` to the process `identity` read, only if its pid still has that version.
pub fn signal(identity: &Identity, sig: libc::c_int) -> Result<Sent, NativeError> {
    let mut token = [0u32; 8];
    token[5] = identity.pid;
    token[7] = identity.pid_version as u32;
    // SAFETY: the token is a valid, writable `audit_token_t` for the call's duration.
    let answer = unsafe { proc_signal_with_audittoken(&raw mut token, sig) };
    if answer == 0 {
        return Ok(Sent::Delivered);
    }
    // The wrapper answers the errno itself, and also sets errno.
    let code = if answer > 0 { answer } else { io::Error::last_os_error().raw_os_error().unwrap_or(0) };
    match code {
        libc::ESRCH => Ok(Sent::Stale),
        libc::EPERM => Ok(Sent::NotPermitted),
        _ => Err(NativeError::Call {
            call: "proc_signal_with_audittoken",
            source: io::Error::from_raw_os_error(code),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    fn spawn_sleep() -> std::process::Child {
        Command::new("/bin/sleep")
            .arg("30")
            .stdin(Stdio::null())
            .spawn()
            .expect("sleep")
    }

    #[test]
    fn a_child_reads_with_this_process_as_parent() {
        let mut child = spawn_sleep();
        let me = identity(std::process::id()).expect("me").expect("alive");
        let read = identity(child.id()).expect("read").expect("alive");
        assert_eq!(read.ppid, me.pid);
        assert_ne!(read.unique_id, me.unique_id);
        assert!(child_pids(me.pid).expect("children").contains(&child.id()));
        child.kill().ok();
        child.wait().ok();
    }

    #[test]
    fn a_stale_version_is_refused_and_the_current_one_delivers() {
        let mut child = spawn_sleep();
        let read = identity(child.id()).expect("read").expect("alive");
        let stale = Identity {
            pid_version: read.pid_version.wrapping_add(1),
            ..read
        };
        assert_eq!(signal(&stale, libc::SIGTERM).expect("stale"), Sent::Stale);
        assert!(child.try_wait().expect("wait").is_none(), "still running");
        assert_eq!(signal(&read, libc::SIGTERM).expect("sent"), Sent::Delivered);
        let status = child.wait().expect("ended");
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(libc::SIGTERM));
    }

    #[test]
    fn exec_changes_the_version() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "read _; exec /bin/sleep 30"])
            .stdin(Stdio::piped())
            .spawn()
            .expect("sh");
        let before = identity(child.id()).expect("read").expect("alive");
        use std::io::Write;
        child.stdin.take().expect("stdin").write_all(b"\n").expect("go");
        let mut after = before;
        for _ in 0..200 {
            after = identity(child.id()).expect("read").expect("alive");
            if after.pid_version != before.pid_version {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_ne!(after.pid_version, before.pid_version);
        assert_eq!(after.unique_id, before.unique_id);
        assert_eq!(signal(&before, libc::SIGKILL).expect("stale"), Sent::Stale);
        assert_eq!(signal(&after, libc::SIGKILL).expect("sent"), Sent::Delivered);
        child.wait().ok();
    }
}
