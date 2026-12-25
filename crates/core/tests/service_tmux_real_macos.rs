//! `service down`, `restart` of a stopped service and of two running ones, and a whole `down` of the tmux provider on
//! macOS, against a real tmux on a server of the tree's own socket, through the library as the binary runs it. Each process is checked by its pid, and an
//! unrelated session of the same server must survive every step. Skipped, saying so, when there is no tmux.
#![cfg(target_os = "macos")]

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

/// Where Homebrew or the system puts tmux on a Mac.
const TMUX: [&str; 3] = [
    "/opt/homebrew/bin/tmux",
    "/usr/local/bin/tmux",
    "/usr/bin/tmux",
];

/// Two services of the workspace scope in two panes the layout hook makes, each writing the pid of its own `sh`, not
/// the pane's, before it becomes `sleep`; `api` ignores `TERM`, so only the `KILL` after the grace ends it.
const SERVICES: &str = "\
workspace_layout_hook = 'layout.sh'\n\n\
[[service]]\nname = 'api'\ntarget = '0.0'\nscope = 'workspace'\nlog = 'pane'\n\
cmd = \"trap '' TERM; sh -c 'echo $$ >>api.pids; exec sleep 600'\"\n\n\
[[service]]\nname = 'db'\ntarget = '0.1'\nscope = 'workspace'\nlog = 'pane'\n\
cmd = \"sh -c 'echo $$ >>db.pids; exec sleep 600'\"\n";

/// A tmux server of the tree's own socket, killed when dropped.
struct Server {
    tree: TempTree,
    root: PathBuf,
    tmux: String,
}

impl Server {
    /// Runs the tree's tmux with `args` and answers its output; `None` when it fails.
    fn tmux(&self, args: &[&str]) -> Option<String> {
        let mut invocation = self.tree.invocation(&self.tree.root().join("bin/tmux"));
        invocation.args = args.iter().map(|arg| (*arg).into()).collect();
        let ended = invoke(invocation).expect("tmux ran");
        (ended.exit == Exit::Code(0))
            .then(|| String::from_utf8_lossy(&ended.stdout).trim().to_owned())
    }

    fn run(&self, args: &[&str]) -> in_process::Ended {
        InProcess::new(args)
            .cwd(&self.root)
            .pinned(&self.tree.env())
            .run()
    }

    /// The pids `service`'s command wrote, waiting a bounded time for at least `count`.
    fn pids(&self, service: &str, count: usize) -> Vec<i32> {
        let file = self.root.join(format!("{service}.pids"));
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let pids: Vec<i32> = fs::read_to_string(&file)
                .unwrap_or_default()
                .lines()
                .filter_map(|line| line.trim().parse().ok())
                .collect();
            if pids.len() >= count || Instant::now() > deadline {
                return pids;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The pane shells of the session.
    fn shells(&self) -> Vec<i32> {
        self.tmux(&[
            "list-panes",
            "-s",
            "-t",
            "=winter-workspace:",
            "-F",
            "#{pane_pid}",
        ])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.parse().ok())
        .collect()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let mut invocation = self
            .tree
            .invocation(&self.tree.root().join("bin/kill-server"));
        invocation.cwd = self.tree.root().to_path_buf();
        match invoke(invocation) {
            Ok(ended) if ended.exit == Exit::Code(0) => {}
            Ok(ended) => eprintln!(
                "the tmux server may remain: {:?} ({})",
                ended.exit, self.tmux
            ),
            Err(failure) => eprintln!("the tmux server may remain: {:?}", failure.kind),
        }
    }
}

fn server() -> Option<Server> {
    let Some(tmux) = TMUX.iter().find(|path| Path::new(path).is_file()) else {
        eprintln!("skipped: no tmux at {TMUX:?}");
        return None;
    };
    let tree = TempTree::new().expect("a tree");
    let bin = tree.root().join("bin");
    let socket = tree.root().join("t.sock");
    let conf = tree.root().join("tmux.conf");
    fs::write(&conf, "set -g default-shell /bin/sh\n").expect("the conf");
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
    let root = WorkspaceBuilder::new(&tree)
        .config(WORKSPACE)
        .file(CONFIG, SERVICES.as_bytes())
        .build()
        .expect("a workspace")
        .root;
    let root = fs::canonicalize(root).expect("a canonical root");
    // The tree's `tmux` is first on the pinned `PATH`, so the hook splits the session on the tree's server.
    tree.executable(
        &root.join(".winter/config/service-tmux/layout.sh"),
        "#!/bin/sh\nexec tmux split-window -d -t \"=$WINTER_TMUX_SESSION:0\"\n",
    )
    .expect("the layout hook");
    Some(Server {
        tree,
        root,
        tmux: (*tmux).to_owned(),
    })
}

/// Whether `pid` still runs, as `kill(pid, 0)` tells.
fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 delivers nothing; it only asks whether the pid can be signalled.
    unsafe { libc::kill(pid, 0) == 0 }
}

/// Waits a bounded time for every pid of `pids` to end, and answers those that still run.
fn ended(pids: &[i32]) -> Vec<i32> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left: Vec<i32> = pids.iter().copied().filter(|&pid| alive(pid)).collect();
        if left.is_empty() || Instant::now() > deadline {
            return left;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn succeeded(ended: &in_process::Ended, step: &str) {
    assert!(
        matches!(ended.termination, Termination::Success),
        "{step}: {:?}: {}",
        ended.termination,
        ended.stderr
    );
}

#[test]
fn macos_down_of_one_service_restart_and_a_whole_down_end_only_their_processes() {
    let Some(server) = server() else {
        return;
    };
    succeeded(&server.run(&["service", "up", "workspace"]), "up");
    let api = server.pids("api", 1);
    let db = server.pids("db", 1);
    assert_eq!((api.len(), db.len()), (1, 1), "both services started");
    let shells = server.shells();
    assert_eq!(shells.len(), 2, "{shells:?}");
    server
        .tmux(&["new-session", "-d", "-s", "unrelated", "sleep 900"])
        .expect("an unrelated session");
    let unrelated: i32 = server
        .tmux(&["display-message", "-p", "-t", "=unrelated:", "#{pane_pid}"])
        .and_then(|pid| pid.parse().ok())
        .expect("its pid");

    succeeded(
        &server.run(&["service", "down", "workspace/api"]),
        "down api",
    );
    assert_eq!(
        ended(&api),
        Vec::<i32>::new(),
        "api, which ignores TERM, ended"
    );
    assert!(db.iter().all(|&pid| alive(pid)), "db stays");
    assert!(
        shells.iter().all(|&pid| alive(pid)),
        "both pane shells stay"
    );
    assert!(alive(unrelated), "the unrelated session stays");

    succeeded(
        &server.run(&["service", "restart", "workspace/api"]),
        "restart api",
    );
    let restarted = server.pids("api", 2);
    assert_eq!(restarted.len(), 2, "restart started api again");
    assert!(alive(restarted[1]), "the new api runs");
    assert!(db.iter().all(|&pid| alive(pid)), "db stays");
    assert!(
        shells.iter().all(|&pid| alive(pid)),
        "both pane shells stay"
    );

    // A restart of a running service replaces its process and leaves the rest.
    succeeded(
        &server.run(&["service", "restart", "workspace/db"]),
        "restart a running db",
    );
    let db = server.pids("db", 2);
    assert_eq!(db.len(), 2, "restart started db again");
    assert_eq!(ended(&db[..1]), Vec::<i32>::new(), "the old db ended");
    assert!(alive(db[1]), "the new db runs");
    assert!(alive(restarted[1]), "api stays");
    assert!(
        shells.iter().all(|&pid| alive(pid)),
        "both pane shells stay"
    );
    assert!(alive(unrelated), "the unrelated session stays");

    // A running api ignores TERM, so its restart ends it by KILL after the grace.
    succeeded(
        &server.run(&["service", "restart", "workspace/api"]),
        "restart a running api",
    );
    let restarted = server.pids("api", 3);
    assert_eq!(restarted.len(), 3, "restart started api a third time");
    assert_eq!(
        ended(&restarted[1..2]),
        Vec::<i32>::new(),
        "the running api ended"
    );
    assert!(alive(restarted[2]), "the new api runs");
    assert!(alive(db[1]), "db stays");
    assert!(
        shells.iter().all(|&pid| alive(pid)),
        "both pane shells stay"
    );

    succeeded(&server.run(&["service", "down", "workspace"]), "whole down");
    assert!(
        server
            .tmux(&["has-session", "-t", "=winter-workspace:"])
            .is_none(),
        "the session is gone"
    );
    let all: Vec<i32> = restarted[2..]
        .iter()
        .chain(&db[1..])
        .chain(&shells)
        .copied()
        .collect();
    assert_eq!(
        ended(&all),
        Vec::<i32>::new(),
        "nothing of the session is left"
    );
    assert!(alive(unrelated), "the unrelated session stays");
}
