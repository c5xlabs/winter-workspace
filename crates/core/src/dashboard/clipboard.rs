//! Handing a copied text to a clipboard: a program of the desktop, tmux, or else the terminal itself.

use std::ffi::OsStr;
use std::time::Duration;

use super::work::WorkerPorts;
use crate::process::ProcessEnv;
use crate::programs::{Call, Exit, Group, Program, Stdin};

/// Who took the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// A program of the desktop put it on the clipboard.
    Clipboard,
    /// tmux took it, and passes it on to the terminal it is drawn on.
    Tmux,
    /// No program did, which leaves the terminal.
    Nobody,
}

/// How long one program may take.
const TIMEOUT: Duration = Duration::from_secs(3);

/// The buffer of tmux, which `-w` also sends to the clipboard of the terminal outside: tmux takes no such request from
/// a program inside it unless its `set-clipboard` is `on`.
const TMUX: &str = "tmux load-buffer -w -";

/// The clipboard programs of the desktop the process is on, most fitting first. There is none over SSH, where the
/// desktop is not the one the user sits at.
fn desktop(env: &ProcessEnv, os: &str) -> Vec<&'static str> {
    let set = |name: &str| env.get(name).is_some_and(|value| !value.is_empty());
    if set("SSH_CONNECTION") || set("SSH_TTY") {
        return Vec::new();
    }
    let mut programs = Vec::new();
    if os == "macos" {
        programs.push("pbcopy");
    }
    if set("WAYLAND_DISPLAY") {
        programs.push("wl-copy");
    }
    if set("DISPLAY") {
        programs.extend(["xclip -selection clipboard", "xsel --clipboard --input"]);
    }
    programs
}

/// Offers `text` to the programs that fit. In tmux its buffer gets the text also when the desktop's clipboard has
/// it, since the terminal tmux is drawn on can be another machine's.
pub(super) fn offer(ports: &WorkerPorts<'_>, text: &str) -> Taken {
    let give = |program: &&str| hand(ports, program, text);
    let desktop = desktop(ports.env, ports.host.os()).iter().any(give);
    let tmux = ports.env.get("TMUX").is_some_and(|value| !value.is_empty()) && give(&TMUX);
    match (desktop, tmux) {
        (true, _) => Taken::Clipboard,
        (false, true) => Taken::Tmux,
        (false, false) => Taken::Nobody,
    }
}

/// Whether `program` took `text` on its stdin.
fn hand(ports: &WorkerPorts<'_>, program: &str, text: &str) -> bool {
    // A program that serves the clipboard stays behind, and would hold the pipes of this call open.
    let line = format!("{program} >/dev/null 2>&1");
    let call = Call {
        program: Program::Shell,
        args: &[OsStr::new(&line)],
        cwd: ports.start,
        timeout: Some(TIMEOUT),
        env: &[],
        remove: &[],
        stdin: Stdin::Null,
        group: Group::Own,
        interrupts: None,
    };
    ports
        .programs
        .run_input(&call, text.as_bytes(), None)
        .is_ok_and(|finished| finished.exit == Exit::Code(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_is_used_where_the_user_sits_at_it() {
        let of = |names: &[&str], os| {
            let env = ProcessEnv::from_vars(names.iter().map(|&name| (name.into(), "set".into())));
            desktop(&env, os)
        };
        assert_eq!(of(&[], "linux"), Vec::<&str>::new());
        assert_eq!(of(&[], "macos"), ["pbcopy"]);
        assert_eq!(
            of(&["WAYLAND_DISPLAY", "DISPLAY"], "linux"),
            [
                "wl-copy",
                "xclip -selection clipboard",
                "xsel --clipboard --input"
            ]
        );
        for remote in ["SSH_CONNECTION", "SSH_TTY"] {
            assert!(of(&["WAYLAND_DISPLAY", remote], "linux").is_empty());
            assert!(of(&[remote], "macos").is_empty());
        }
    }
}
