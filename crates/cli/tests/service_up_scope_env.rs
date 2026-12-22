//! `service up` through the built binary with a stand-in `winter` on `PATH` that refuses the legacy `env`
//! command, as the launcher does without legacy enabled. Each provider's launch line, as the supervisor or the
//! pane would run it, is then run in `/bin/sh` and must still give the service its scope's variables.

use std::fs;
use std::path::{Path, PathBuf};

use winter_workspace_test_support::{Exit, Observation, TempTree, WorkspaceBuilder, invoke};

const BINARY: &str = env!("CARGO_BIN_EXE_winter-workspace");

const WORKSPACE: &str = "base_port = 4000\nports_per_env = 20\nservice_prefix = 'winter'\n\n\
[env.feature.vars]\nGREETING = 'hello'\n";
const STATE: &str = "[env_index]\nalpha = 1\n";

/// A stand-in for the launcher without legacy enabled: it refuses `env`, and records that it was asked.
const LEGACY_WINTER: &str = r#"#!/bin/sh
: >"@TREE@/winter-called"
if [ "$1" = env ]; then
    echo "winter: 'env' is a legacy command; enable legacy Winter to run it" >&2
    exit 2
fi
exit 0
"#;

/// A stand-in `process-compose`: it prints a version the provider drives, leaves a socket file at the path
/// after `-u` of `up`, and lists no process.
const PROCESS_COMPOSE: &str = r#"#!/bin/sh
[ "$1" = -U ] && shift 3
case $1 in
    version) printf 'Version: v1.122.0\n' ;;
    up)
        while [ $# -gt 0 ]; do
            [ "$1" = -u ] && : >"$2"
            shift
        done
        ;;
    process) [ "$2" = list ] && printf '[]\n' ;;
esac
exit 0
"#;

/// A stand-in `tmux`: no session at first, one pane of pid 101, and each `send-keys` line kept in `sent`.
const TMUX: &str = r#"#!/bin/sh
case $3 in
    list-panes) printf '0.0 101\n' ;;
    send-keys) printf '%s' "$6" >"@TREE@/sent" ;;
esac
exit 0
"#;

struct Fixture {
    tree: TempTree,
    root: PathBuf,
    path: String,
}

/// A workspace with the environment `alpha`, `config` written at `config_path`, and the stand-ins of `programs`
/// and the refusing `winter` in the tree's `bin/`, which leads `PATH`.
fn fixture(config_path: &str, config: &str, programs: &[(&str, &str)]) -> Fixture {
    let tree = TempTree::new().expect("a tree");
    let at = tree.root().display().to_string();
    let bin = tree.root().join("bin");
    for (name, script) in [("winter", LEGACY_WINTER)].iter().chain(programs) {
        tree.executable(&bin.join(name), &script.replace("@TREE@", &at))
            .expect("a stand-in");
    }
    let runtime = tree.root().join("run");
    fs::create_dir(&runtime).expect("the runtime directory");
    let root = WorkspaceBuilder::new(&tree)
        .config(WORKSPACE)
        .state(STATE)
        .file(config_path, config.as_bytes())
        .build()
        .expect("a workspace")
        .root;
    let root = fs::canonicalize(root).expect("a canonical root");
    fs::create_dir(root.join("alpha")).expect("the environment");
    let pinned = tree.env();
    let base = pinned
        .variables()
        .find(|(name, _)| *name == "PATH")
        .map(|(_, value)| value.to_str().expect("UTF-8").to_owned())
        .expect("a pinned PATH");
    let path = format!("{}:{base}", bin.display());
    Fixture { tree, root, path }
}

impl Fixture {
    fn run(&self, executable: &Path, args: &[&str], cwd: &Path) -> Observation {
        let mut invocation = self.tree.invocation(executable);
        invocation.args = args.iter().map(Into::into).collect();
        invocation.cwd = cwd.to_path_buf();
        invocation.env.set("PATH", &self.path);
        invocation.env.set(
            "XDG_RUNTIME_DIR",
            self.tree.root().join("run").to_str().expect("UTF-8"),
        );
        invocation.env.remove("WINTER_ENV");
        invoke(invocation).expect("an observation")
    }

    fn up(&self, target: &str) {
        let up = self.run(Path::new(BINARY), &["service", "up", target], &self.root);
        assert_eq!(up.exit, Exit::Code(0), "{up:?}");
    }

    /// Runs `line` in `/bin/sh` at `cwd` as the service's shell would, and answers the environment its command
    /// printed to `seen`.
    fn launch(&self, line: &str, cwd: &Path) -> String {
        let ran = self.run(Path::new("/bin/sh"), &["-c", line], cwd);
        assert_eq!(ran.exit, Exit::Code(0), "{line}: {ran:?}");
        fs::read_to_string(self.seen()).expect("the service ran")
    }

    fn seen(&self) -> PathBuf {
        self.tree.root().join("seen")
    }

    #[track_caller]
    fn assert_scope_reached(&self, seen: &str, line: &str) {
        let lines: Vec<&str> = seen.lines().collect();
        assert!(lines.contains(&"WINTER_ENV=alpha"), "{seen}");
        assert!(lines.contains(&"GREETING=hello"), "{seen}");
        assert!(!line.contains("winter env"), "{line}");
        assert!(
            !self.tree.root().join("winter-called").exists(),
            "the launch line ran `winter`: {line}"
        );
    }
}

#[test]
fn a_process_compose_service_gets_its_scope_without_legacy_winter() {
    let fixture = fixture(
        ".winter/config/service-process-compose/config.toml",
        "",
        &[("process-compose", PROCESS_COMPOSE)],
    );
    let cmd = format!("env > '{}'", fixture.seen().display());
    fs::write(
        fixture
            .root
            .join(".winter/config/service-process-compose/config.toml"),
        format!("[[service]]\nname = 'api'\ncmd = \"{cmd}\"\nscope = 'project'\n"),
    )
    .expect("the configuration");

    fixture.up("alpha/api");

    let project = fixture
        .root
        .join("alpha/.winter/process-compose/config.json");
    let project: serde_json::Value =
        serde_json::from_slice(&fs::read(&project).expect("the project file")).expect("JSON");
    let process = &project["processes"]["api"];
    let line = process["command"].as_str().expect("a command");
    let cwd = PathBuf::from(process["working_dir"].as_str().expect("a directory"));
    let seen = fixture.launch(line, &cwd);
    fixture.assert_scope_reached(&seen, line);
}

#[test]
fn a_tmux_service_gets_its_scope_without_legacy_winter() {
    let fixture = fixture(
        ".winter/config/service-tmux/config.toml",
        "",
        &[
            ("tmux", TMUX),
            ("pgrep", "#!/bin/sh\nexit 1\n"),
            ("ps", "#!/bin/sh\nexit 0\n"),
        ],
    );
    let cmd = format!("env > '{}'", fixture.seen().display());
    fs::write(
        fixture.root.join(".winter/config/service-tmux/config.toml"),
        format!(
            "[[service]]\nname = 'api'\ntarget = '0.0'\nscope = 'project'\nlog = 'pane'\ncmd = \"{cmd}\"\n"
        ),
    )
    .expect("the configuration");

    fixture.up("alpha");

    let line = fs::read_to_string(fixture.tree.root().join("sent")).expect("a line was sent");
    let seen = fixture.launch(&line, &fixture.root);
    fixture.assert_scope_reached(&seen, &line);
}
