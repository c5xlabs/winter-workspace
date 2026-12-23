//! `service up` of the tmux provider against a real tmux, on a server of the tree's own socket: a long `cmd` in a
//! workspace of a long path starts, also when the pane's shell is slow to start, and a line a pane cannot take is
//! refused before anything is sent. Each test is skipped, saying so, when there is no tmux at `/usr/bin/tmux` or
//! `/bin/tmux`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use winter_workspace_core::Termination;
use winter_workspace_test_support::{Exit, TempTree, WorkspaceBuilder, invoke};

#[path = "support/in_process.rs"]
mod in_process;

use in_process::InProcess;

const WORKSPACE: &str = "base_port = 4000\nports_per_env = 20\nservice_prefix = 'winter'\n";
const CONFIG: &str = ".winter/config/service-tmux/config.toml";

/// Where a tmux on the pinned `PATH` outside the tree may be.
const TMUX: [&str; 2] = ["/usr/bin/tmux", "/bin/tmux"];

/// A tmux server of the tree's own socket, killed when dropped.
struct Server {
    tree: TempTree,
    root: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        // The workspace, the default working directory of an invocation, was moved away.
        let script = self.tree.root().join("bin/kill-server");
        let mut invocation = self.tree.invocation(&script);
        invocation.cwd = self.tree.root().to_path_buf();
        match invoke(invocation) {
            Ok(ended) if ended.exit == Exit::Code(0) => {}
            Ok(ended) => eprintln!("the tmux server may remain: {:?}", ended.exit),
            Err(failure) => eprintln!("the tmux server may remain: {:?}", failure.kind),
        }
    }
}

/// A workspace whose root path is at least 170 characters long, `depth` directories of 80 characters below the tree,
/// declaring `config`, with a `tmux` of the tree that
/// runs the real one on the tree's socket and starts each pane's shell after two seconds; `None` with no tmux.
fn server(config: &str, depth: usize) -> Option<Server> {
    let Some(tmux) = TMUX.iter().find(|path| Path::new(path).is_file()) else {
        eprintln!("skipped: no tmux at {TMUX:?}");
        return None;
    };
    let tree = TempTree::new().expect("a tree");
    let bin = tree.root().join("bin");
    let socket = tree.root().join("t.sock");
    let conf = tree.root().join("tmux.conf");
    let shell = bin.join("slow-sh");
    tree.executable(&shell, "#!/bin/sh\nsleep 2\nexec /bin/sh -i\n")
        .expect("the shell");
    fs::write(
        &conf,
        format!("set -g default-shell '{}'\n", shell.display()),
    )
    .expect("the conf");
    let run = format!("'{tmux}' -S '{}' -f '{}'", socket.display(), conf.display());
    tree.executable(
        &bin.join("tmux"),
        &format!("#!/bin/sh\nexec {run} \"$@\"\n"),
    )
    .expect("the tmux");
    tree.executable(
        &bin.join("kill-server"),
        &format!("#!/bin/sh\n{run} kill-server 2>/dev/null; exit 0\n"),
    )
    .expect("the kill");
    // No pane holds a child as far as `up` can tell, which leaves its launch alone.
    tree.executable(&bin.join("pgrep"), "#!/bin/sh\nexit 1\n")
        .expect("the pgrep");
    tree.executable(&bin.join("ps"), "#!/bin/sh\nexit 0\n")
        .expect("the ps");
    let built = WorkspaceBuilder::new(&tree)
        .config(WORKSPACE)
        .file(CONFIG, config.as_bytes())
        .build()
        .expect("a workspace")
        .root;
    let mut deep = tree.root().to_path_buf();
    for at in 0..depth {
        deep.push(format!("{at}{}", "d".repeat(79)));
    }
    fs::create_dir_all(deep.parent().expect("a parent")).expect("the parent");
    fs::rename(&built, &deep).expect("the move");
    let root = fs::canonicalize(deep).expect("a canonical root");
    assert!(root.as_os_str().len() >= 170, "{}", root.display());
    Some(Server { tree, root })
}

/// Waits a bounded time for `file` to appear.
fn appears(file: &Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if file.exists() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

/// A `cmd` of at least `length` characters whose end writes `started` into the workspace root, then stays, so a
/// line cut off anywhere writes nothing.
fn up_starts_a_command_of(length: usize) {
    let filler = "a".repeat(length);
    let config = format!(
        "[[service]]\nname = 'web'\ntarget = '0.0'\nscope = 'workspace'\nlog = 'pane'\n\
         cmd = ': {filler}; echo started >started; exec sleep 600'\n"
    );
    let Some(server) = server(&config, 2) else {
        return;
    };

    let ended = InProcess::new(&["service", "up", "workspace"])
        .cwd(&server.root)
        .pinned(&server.tree.env())
        .run();

    assert!(
        matches!(ended.termination, Termination::Success),
        "{:?}: {}",
        ended.termination,
        ended.stderr
    );
    assert!(
        appears(&server.root.join("started")),
        "a command of {length} characters did not start"
    );
}

#[test]
fn a_command_of_3500_characters_starts_in_a_long_path_behind_a_slow_shell() {
    up_starts_a_command_of(3500);
}

#[test]
fn a_command_of_6000_characters_starts_in_a_long_path_behind_a_slow_shell() {
    up_starts_a_command_of(6000);
}

#[test]
fn a_launch_line_too_long_for_a_pane_is_refused_naming_the_service_and_nothing_is_sent() {
    // The typed line names paths of a root this deep three times, which is longer than a pane takes.
    let config = "[[service]]\nname = 'web'\ntarget = '0.0'\nscope = 'workspace'\nlog = 'pane'\n\
         cmd = 'echo started >started; exec sleep 600'\n";
    let Some(server) = server(config, 18) else {
        return;
    };

    let ended = InProcess::new(&["service", "up", "workspace"])
        .cwd(&server.root)
        .pinned(&server.tree.env())
        .run();

    assert!(
        matches!(ended.termination, Termination::Provider(1)),
        "{:?}: {}",
        ended.termination,
        ended.stderr
    );
    assert!(
        ended.stderr.contains("'web'") && ended.stderr.contains("longer than the 4000"),
        "{}",
        ended.stderr
    );
    assert!(!server.root.join(".winter/logs/web.launch").exists());
}
