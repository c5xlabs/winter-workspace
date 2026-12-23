//! `service status` of an environment whose name holds uppercase letters, with docker, process-compose, and tmux
//! all active, against stand-ins of every program they call: docker reports its services stopped with no call,
//! and the other providers still start, report, and stop theirs.

use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use winter_workspace_core::Termination;
use winter_workspace_test_support::{PinnedEnv, TempTree, WorkspaceBuilder};

#[path = "support/in_process.rs"]
mod in_process;

use in_process::{Ended, InProcess};

const WORKSPACE: &str = "base_port = 4000\nports_per_env = 20\nservice_prefix = 'demo'\n";
const STATE: &str = "[env_index]\nGamma = 1\n";

const DOCKER: &str = ".winter/config/service-docker/config.toml";
const COMPOSE: &str = ".winter/config/service-docker/compose.yaml";
const PROCESS_COMPOSE: &str = ".winter/config/service-process-compose/config.toml";
const TMUX: &str = ".winter/config/service-tmux/config.toml";

/// The stand-in of one program, of shell builtins alone, since the `PATH` holds nothing else. Each call takes the
/// next free number under `calls/` by creating that file with no clobbering, which only one of several calls at
/// once can, and records its program and arguments there, each ended by a NUL. A process-compose `up` leaves a file at the path
/// after its `-u`, and its `version` prints a version the provider drives. Every call then answers what the files
/// of `answers/` hold for its key: `tmux-<subcommand>` for tmux, `process-compose-<subcommand>` for
/// process-compose, else the program's name.
const STUB: &str = r#"#!/bin/sh
tree='@TREE@'
program='@PROGRAM@'
n=1
set -C
while ! true 2>/dev/null >"$tree/calls/$n"; do n=$((n + 1)); done
set +C
{ printf '%s\0' "$program"; for word in "$@"; do printf '%s\0' "$word"; done; } >>"$tree/calls/$n"
key=$program
case $program in
    tmux) key=tmux-$3 ;;
    process-compose)
        [ "$1" = -U ] && shift 3
        key=process-compose-$1
        case $1 in
            version) printf 'Version: v1.122.0\n' ;;
            up)
                while [ $# -gt 0 ]; do
                    [ "$1" = -u ] && : >"$2"
                    shift
                done
                ;;
            process) key=process-compose-$1-$2 ;;
        esac
        ;;
esac
answer="$tree/answers/$key"
if [ -f "$answer.out" ]; then
    while IFS= read -r line || [ -n "$line" ]; do printf '%s\n' "$line"; done <"$answer.out"
fi
exit 0
"#;

struct Fixture {
    tree: TempTree,
    root: PathBuf,
    env: PinnedEnv,
}

/// A workspace with the environment `Gamma` and the docker service `box`, the process-compose service `app`, and
/// the tmux service `web` of every environment, and the pane `shell` of the workspace for the start every `up`
/// makes of it, with the stand-ins on a `PATH` of the tree's `bin/` alone.
fn fixture() -> Fixture {
    let tree = TempTree::new().expect("a tree");
    for program in ["docker", "process-compose", "tmux", "pgrep", "ps"] {
        let script = STUB
            .replace("@TREE@", &tree.root().display().to_string())
            .replace("@PROGRAM@", program);
        tree.executable(&tree.root().join("bin").join(program), &script)
            .expect("a stand-in");
    }
    fs::create_dir(tree.root().join("answers")).expect("the answers");
    let runtime = tree.root().join("run");
    fs::create_dir(&runtime).expect("the runtime directory");
    let root = WorkspaceBuilder::new(&tree)
        .config(WORKSPACE)
        .state(STATE)
        .file(
            DOCKER,
            b"environment_compose_file = 'compose.yaml'\n\n[[service]]\nname = 'box'\n",
        )
        .file(COMPOSE, b"services: {}\n")
        .file(
            PROCESS_COMPOSE,
            b"[[service]]\nname = 'app'\ncmd = 'run-app'\nscope = 'project'\n",
        )
        .file(
            TMUX,
            b"[[service]]\nname = 'web'\ntarget = '0.0'\nscope = 'project'\ncmd = 'run-web'\nlog = 'file'\n\n\
              [[service]]\nname = 'shell'\ntarget = '0.0'\nscope = 'workspace'\ncmd = 'run-shell'\n",
        )
        .build()
        .expect("a workspace")
        .root;
    let root = fs::canonicalize(root).expect("a canonical root");
    fs::create_dir(root.join("Gamma")).expect("the environment");
    let mut env = tree.env();
    env.set("PATH", tree.root().join("bin").to_str().expect("UTF-8"));
    env.set("XDG_RUNTIME_DIR", runtime.to_str().expect("UTF-8"));
    Fixture { tree, root, env }
}

impl Fixture {
    fn run(&self, args: &[&str]) -> Ended {
        InProcess::new(args).cwd(&self.root).pinned(&self.env).run()
    }

    fn answer(&self, key: &str, stdout: &str) {
        let answers = self.tree.root().join("answers");
        fs::write(answers.join(format!("{key}.out")), stdout).expect("the stdout");
    }

    /// The calls the stand-ins recorded since the last reading, each its program and then its arguments.
    fn calls(&self) -> Vec<Vec<String>> {
        let calls = self.tree.root().join("calls");
        let mut numbers: Vec<u32> = fs::read_dir(&calls)
            .expect("the calls")
            .map(|entry| {
                let name = entry.expect("a call").file_name();
                name.to_str().expect("a number").parse().expect("a number")
            })
            .collect();
        numbers.sort_unstable();
        numbers
            .into_iter()
            .map(|number| {
                let call = calls.join(number.to_string());
                let text = fs::read_to_string(&call).expect("a record");
                fs::remove_file(&call).expect("a call read");
                let mut words: Vec<String> = text.split('\0').map(str::to_owned).collect();
                assert_eq!(words.pop().as_deref(), Some(""), "call {number} is whole");
                words
            })
            .collect()
    }
}

#[track_caller]
fn assert_success(ended: &Ended, what: &str) {
    assert!(
        matches!(ended.termination, Termination::Success),
        "{what}: {:?}: {} {}",
        ended.termination,
        ended.stdout,
        ended.stderr
    );
}

/// The name and state of each service of `Gamma` in a status document.
fn states(ended: &Ended) -> Vec<(String, String)> {
    let document: Value = serde_json::from_str(&ended.stdout).expect("JSON");
    let envs = document["envs"].as_array().expect("envs");
    let mut states: Vec<(String, String)> = envs
        .iter()
        .filter(|env| env["env"] == "Gamma")
        .flat_map(|env| env["services"].as_array().expect("services"))
        .map(|service| {
            let text = |key: &str| service[key].as_str().expect("text").to_owned();
            (text("name"), text("state"))
        })
        .collect();
    states.sort();
    states
}

fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(name, state)| ((*name).to_owned(), (*state).to_owned()))
        .collect()
}

#[test]
fn a_mixed_case_environment_is_reported_by_every_provider_and_its_other_services_start_and_stop() {
    let fixture = fixture();
    let root = fixture.root.display().to_string();

    for target in ["Gamma/app", "Gamma/web"] {
        fixture.answer("tmux-list-sessions", "");
        fixture.answer("tmux-list-panes", "0.0 101\n");
        let up = fixture.run(&["service", "up", target]);
        assert_success(&up, target);
    }
    assert!(
        fixture.calls().iter().all(|call| call[0] != "docker"),
        "no docker call starts a service of another provider"
    );

    fixture.answer(
        "tmux-list-sessions",
        &format!("demo-Gamma\t{root}\tGamma\n"),
    );
    // The stand-in tmux runs no launch line, so the pane shell's write of its pid on reaching `cmd` is made here.
    let marker = fixture.root.join("Gamma/.winter/logs/web.launched");
    fs::write(&marker, "101\n").expect("the launch marker");
    fixture.answer("pgrep", "9001\n");
    fixture.answer(
        "process-compose-process-list",
        "[{\"name\": \"app\", \"status\": \"Running\"}]\n",
    );
    for args in [
        &["service", "status", "--json"][..],
        &["service", "status", "--json", "Gamma"],
    ] {
        let status = fixture.run(args);

        assert_success(&status, &format!("{args:?}"));
        assert_eq!(
            states(&status),
            pairs(&[("app", "running"), ("box", "stopped"), ("web", "running")]),
            "{args:?}: {}",
            status.stdout
        );
        assert!(
            fixture.calls().iter().all(|call| call[0] != "docker"),
            "{args:?}"
        );
    }

    // No pane holds a child, so stopping walks no process tree.
    fixture.answer("pgrep", "");
    for target in ["Gamma/app", "Gamma/web"] {
        let down = fixture.run(&["service", "down", target]);
        assert_success(&down, target);
    }
    let calls = fixture.calls();
    assert!(calls.iter().all(|call| call[0] != "docker"), "{calls:?}");
    assert!(
        calls
            .iter()
            .any(|call| call[0] == "process-compose" && call.contains(&"stop".to_owned())),
        "{calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|call| call[0] == "tmux" && call.contains(&"kill-session".to_owned())),
        "{calls:?}"
    );
}
