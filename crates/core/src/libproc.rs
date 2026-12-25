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
/// `PROC_PIDUNIQIDENTIFIERINFO` of `sys/proc_info.h`, which the kernel answers for a process of any user.
const PROC_PIDUNIQIDENTIFIERINFO: libc::c_int = 17;
/// The size of `struct kinfo_proc` on a 64-bit macOS, whose first field is the process's start as a `timeval`.
const KINFO_PROC_SIZE: usize = 648;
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
        let Some(read) = identity(me)? else {
            return Err(NativeError::Call {
                call: "proc_pidinfo",
                code: libc::ESRCH,
            });
        };
        child_pids(me)?;
        // A harmless signal to this process by a version it does not have proves the kernel compares versions.
        let wrong = ProcessIdentity {
            pid_version: read.pid_version.wrapping_add(1),
            ..read
        };
        match send(&wrong, libc::SIGCONT)? {
            VersionedSent::Stale => Ok(()),
            _ => Err(NativeError::Unexpected {
                call: "proc_signal_with_audittoken",
                what: "delivered a signal addressed to a version the process does not have",
            }),
        }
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
        let number = match signal {
            Signal::Probe => 0,
            Signal::Term => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        send(process, number)
    }
}

/// Sends signal `number` to `process` only while its pid carries the version read.
fn send(process: &ProcessIdentity, number: libc::c_int) -> Result<VersionedSent, NativeError> {
    let send = signal_with_audittoken().ok_or(NativeError::Missing {
        call: "proc_signal_with_audittoken",
    })?;
    let mut token = [0u32; 8];
    token[5] = process.pid;
    token[7] = process.pid_version;
    // SAFETY: the token is a writable `audit_token_t` that outlives the call.
    let answer = unsafe { send(&raw mut token, number) };
    if answer == 0 {
        return Ok(VersionedSent::Delivered);
    }
    // libproc's wrapper answers the errno itself, as a positive number; read errno too, should it answer -1.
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

/// Another user's `pid`, which the kernel describes only through interfaces that skip the same-user check: the
/// short BSD information, the unique identifiers, and the process's `sysctl` entry for its start. When the unique
/// identifiers are refused too, only the pid, parent, and user are read, and the process is marked foreign.
/// `None` when it is gone.
fn foreign(pid: u32) -> Result<Option<ProcessIdentity>, NativeError> {
    let unique = |pid| match read_info::<UniqIdentifierInfo>(pid, PROC_PIDUNIQIDENTIFIERINFO) {
        Ok(Some(read)) => Ok(Read::Ids(read.p_uniqueid, read.p_idversion as u32)),
        Ok(None) => Ok(Read::Gone),
        Err(NativeError::Call {
            code: libc::EPERM, ..
        }) => Ok(Read::Refused),
        Err(error) => Err(error),
    };
    // The identifiers are read on both sides of the other reads, so that what they describe is one process.
    let first = unique(pid)?;
    let Some(short) = read_info::<libc::proc_bsdshortinfo>(pid, libc::PROC_PIDT_SHORTBSDINFO)?
    else {
        return Ok(None);
    };
    let (start, second) = match first {
        Read::Ids(..) => match start(pid)? {
            Some(start) => (start, unique(pid)?),
            None => return Ok(None),
        },
        _ => (0, Read::Refused),
    };
    Ok(compose(
        (short.pbsi_pid, short.pbsi_ppid, short.pbsi_uid),
        first,
        start,
        second,
    ))
}

/// One reading of a process's unique identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Read {
    /// Its unique id and pid version.
    Ids(u64, u32),
    Gone,
    /// The kernel refused to describe them.
    Refused,
}

/// Another user's process from its pid, parent, and user, read between two readings of its identifiers and its
/// start: `None` unless both readings name one process, whose last version is kept; marked foreign, with no
/// identifiers, when the kernel refused the first.
pub(crate) fn compose(
    (pid, ppid, uid): (u32, u32, u32),
    first: Read,
    start: u64,
    second: Read,
) -> Option<ProcessIdentity> {
    let short = ProcessIdentity {
        pid,
        ppid,
        uid,
        start: 0,
        unique_id: 0,
        pid_version: 0,
        foreign: true,
    };
    match (first, second) {
        (Read::Refused, _) => Some(short),
        (Read::Ids(before, _), Read::Ids(after, version)) if before == after => {
            Some(ProcessIdentity {
                start,
                unique_id: after,
                pid_version: version,
                foreign: false,
                ..short
            })
        }
        // Gone, replaced between the readings, or refused only the second time: nothing proves what was read.
        _ => None,
    }
}

/// One `proc_pidinfo` reading of `flavor` into a `T`, whose size the answer must match; `None` when the process is
/// gone, and the call's errno otherwise.
fn read_info<T: Copy>(pid: u32, flavor: libc::c_int) -> Result<Option<T>, NativeError> {
    let mut info = MaybeUninit::<T>::zeroed();
    let expected = size_of::<T>();
    // SAFETY: the buffer is writable for `expected` bytes, and the kernel writes at most that many.
    let got = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            flavor,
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
    // SAFETY: the kernel filled all `expected` bytes, and every `T` read here holds only integer fields.
    Ok(Some(unsafe { info.assume_init() }))
}

/// The seconds since the epoch at which `pid` started, from its `kinfo_proc`; `None` when it is gone.
fn start(pid: u32) -> Result<Option<u64>, NativeError> {
    let mut name = [
        libc::CTL_KERN,
        libc::KERN_PROC,
        libc::KERN_PROC_PID,
        pid as libc::c_int,
    ];
    let mut buffer = [0u8; KINFO_PROC_SIZE];
    let mut size = KINFO_PROC_SIZE;
    // SAFETY: `name` holds the four integers the call reads, and `buffer` is writable for `size` bytes.
    let answer = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            name.len() as libc::c_uint,
            buffer.as_mut_ptr().cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if answer != 0 {
        return Err(NativeError::Call {
            call: "sysctl",
            code: errno(),
        });
    }
    // A pid with no process answers no bytes.
    if size == 0 {
        return Ok(None);
    }
    if size != KINFO_PROC_SIZE {
        return Err(NativeError::Size {
            call: "sysctl",
            got: size,
            expected: KINFO_PROC_SIZE,
        });
    }
    let seconds = i64::from_ne_bytes(buffer[..8].try_into().expect("eight bytes"));
    Ok(Some(seconds.max(0) as u64))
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
mod tests;
