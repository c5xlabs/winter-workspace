//! Whether the pane of a service is taken by a launch, one whose line its shell has not read yet included.
//!
//! The launch marker of a service, `.winter/logs/<service>.launched`, says how far its latest launch came:
//!
//! - `sent <pane pid>.<number>`: the line was typed, or was about to be, and the shell has not read it;
//! - empty: the shell read the line and runs what comes before `cmd`;
//! - a pid: the line reached `cmd` in the shell of that pid.
//!
//! The shell holds the marker open from before it reads it until the line ends, however it ends. So once the
//! marker no longer says `sent`, a shell that does not hold it is done with the line, even at the moments when
//! the line has no child process.

use std::path::Path;
use std::time::Duration;

use super::client::Pane;
use super::declarations::ServiceDecl;
use super::launch::launch_marker;
use super::processes::{ProcessError, ProcessTable};
use crate::services::host::ProviderHost;

/// The pause between two looks at a launch that is not settled yet.
pub(super) const LOOK: Duration = Duration::from_millis(50);
/// How long a shell is given to read a line it was sent before it is sent another.
pub(super) const READING: Duration = Duration::from_secs(5);
/// The age, in seconds, below which the children of a pane that launched nothing may be those of its shell's
/// start-up files.
const STARTING_UP: u64 = 30;

/// What the first word of a marker says while its line is unread.
const SENT: &str = "sent ";

/// The marker text of the launch `number` into the pane of `pid`.
pub(super) fn sent(pid: u32, number: i128) -> String {
    format!("{SENT}{pid}.{number}")
}

/// Whether a marker holding `text` says that `cmd` was not reached.
pub(super) fn before_cmd(text: &[u8]) -> bool {
    let text = text.trim_ascii();
    text.is_empty() || text.starts_with(SENT.as_bytes())
}

/// What a look at the pane of a service finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Occupancy {
    /// Nothing runs there and no line waits to be read.
    Idle,
    /// The service, its launch, or something started by hand runs there.
    Busy,
    /// The shell was sent a line and has not read it.
    Unread,
    /// A new shell that launched nothing has children, which may be those of its start-up files.
    Starting,
}

/// Looks at `pane`, the pane of `service`, whose scope has the root `root`.
pub(super) fn look(
    host: &dyn ProviderHost,
    table: &dyn ProcessTable,
    root: &Path,
    service: &ServiceDecl,
    pane: &Pane,
) -> Result<Occupancy, ProcessError> {
    // The marker comes first: a line it says was read had the marker open before that and has it open until it
    // ends.
    let marker = host.read(&launch_marker(root, &service.name)).ok();
    let text = marker.as_deref().map(<[u8]>::trim_ascii);
    if text.is_some_and(|text| text.starts_with(sent_in(pane).as_bytes())) {
        return Ok(Occupancy::Unread);
    }
    if holds(host, service, pane) {
        return Ok(Occupancy::Busy);
    }
    if table.children(pane.pid)?.is_empty() {
        return Ok(Occupancy::Idle);
    }
    let launched_here =
        text.is_some_and(|text| text.is_empty() || text == pane.pid.to_string().as_bytes());
    if !launched_here
        && table
            .elapsed(pane.pid)
            .is_ok_and(|age| age.is_some_and(|age| age < STARTING_UP))
    {
        return Ok(Occupancy::Starting);
    }
    Ok(Occupancy::Busy)
}

/// Whether the shell of `pane` runs a launch line of `service`: it has the marker open. A marker replaced since
/// the shell opened it reads as `<path> (deleted)`.
pub(super) fn holds(host: &dyn ProviderHost, service: &ServiceDecl, pane: &Pane) -> bool {
    let name = launch_marker(Path::new(""), &service.name);
    host.open_files(pane.pid).iter().any(|open| {
        let open = open.to_string_lossy();
        Path::new(open.strip_suffix(" (deleted)").unwrap_or(&open)).ends_with(&name)
    })
}

/// Whether the shell of `pane` ran the line it was sent before the marker was armed for another, which it then
/// must not be sent. A shell that has the marker open either finds the later launch in it and drops its line, or
/// read it before and says so there.
pub(super) fn overtaken(
    host: &dyn ProviderHost,
    root: &Path,
    service: &ServiceDecl,
    pane: &Pane,
) -> bool {
    let deadline = host.monotonic() + READING;
    loop {
        // In this order: a shell that lets go in between has written the marker by then.
        let held = holds(host, service, pane);
        if !unread(host, root, service, pane) {
            return true;
        }
        if !held {
            return false;
        }
        if host.monotonic() >= deadline {
            return true;
        }
        host.sleep(LOOK);
    }
}

/// Whether the marker says that a line sent to `pane` was not read.
fn unread(host: &dyn ProviderHost, root: &Path, service: &ServiceDecl, pane: &Pane) -> bool {
    host.read(&launch_marker(root, &service.name))
        .is_ok_and(|text| text.starts_with(sent_in(pane).as_bytes()))
}

/// How the marker of an unread launch into `pane` begins.
fn sent_in(pane: &Pane) -> String {
    format!("{SENT}{}.", pane.pid)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::services::host::MemoryHost;
    use crate::services::tmux::declarations::{LogMode, PaneTarget};

    const MARKER: &str = "/ws/.winter/logs/api.launched";

    /// Whether the launch armed as `sent 101.2` is overtaken, when the shell has the marker open and does `next`
    /// during the first pause.
    fn after(next: impl Fn(&MemoryHost) + Send + Sync + 'static) -> bool {
        let host = Arc::new(MemoryHost::default());
        host.create_dir_all(Path::new("/ws/.winter/logs"), 0o755)
            .expect("directory");
        host.replace(Path::new(MARKER), b"sent 101.2\n")
            .expect("marker");
        host.state
            .lock()
            .expect("state")
            .open_files
            .insert(101, vec![format!("{MARKER} (deleted)").into()]);
        let shell = Arc::downgrade(&host);
        host.set_on_sleep(move || next(&shell.upgrade().expect("host")));
        let pane = Pane {
            target: "0.0".to_owned(),
            pid: 101,
            server: None,
        };
        let service = ServiceDecl {
            name: "api".to_owned(),
            target: PaneTarget { window: 0, pane: 0 },
            cmd: "run".to_owned(),
            log: LogMode::File,
            health: None,
            startup: None,
            port: None,
            cwd: None,
            depends_on: Vec::new(),
            env: Vec::new(),
        };
        overtaken(&*host, Path::new("/ws"), &service, &pane)
    }

    #[test]
    fn an_earlier_line_that_was_read_overtakes_a_launch_and_one_that_was_not_is_dropped() {
        assert!(after(|host| host.rewrite(Path::new(MARKER), b"")));
        assert!(!after(|host| {
            host.state.lock().expect("state").open_files.clear();
        }));
        // Never sent into a shell that does not let go.
        assert!(after(|_| {}));
    }
}
