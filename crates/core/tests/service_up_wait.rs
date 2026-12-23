//! `service up`, with and without `--wait`, through the built-in tmux and process-compose providers against
//! stand-in programs of the tree: a wait fails naming a service that is not running and has no health check,
//! passes a service that ends by design, and a repeated tmux `up` launches only the idle panes it should.

use std::fs;
use std::path::PathBuf;

use winter_workspace_core::Termination;
use winter_workspace_test_support::{PinnedEnv, TempTree, WorkspaceBuilder};

#[path = "support/in_process.rs"]
mod in_process;

use in_process::{Ended, InProcess};

const WORKSPACE: &str = "base_port = 4000\nports_per_env = 20\nservice_prefix = 'winter'\n";
const STATE: &str = "[env_index]\nalpha = 1\n";

#[track_caller]
fn assert_exit(ended: &Ended, code: u8) {
    let held = match ended.termination {
        Termination::Success => 0,
        Termination::Provider(held) => held,
        ref other => panic!("{other:?}: {} {}", ended.stdout, ended.stderr),
    };
    assert_eq!(held, code, "{} {}", ended.stdout, ended.stderr);
}

#[track_caller]
fn assert_no_started_notice(ended: &Ended) {
    assert!(
        !ended.stderr.contains("started in session"),
        "{}",
        ended.stderr
    );
}

mod tmux {
    use super::*;

    const CONFIG: &str = ".winter/config/service-tmux/config.toml";

    /// `api`, `web`, and `shell`, a pane with no command, of every environment; none has a health check.
    const SERVICES: &str = "\
[[service]]\nname = 'api'\ntarget = '0.0'\nscope = 'project'\ncmd = 'run-api'\nlog = 'pane'\n\n\
[[service]]\nname = 'web'\ntarget = '0.1'\nscope = 'project'\ncmd = 'run-web'\nlog = 'pane'\n\n\
[[service]]\nname = 'shell'\ntarget = '0.2'\nscope = 'project'\n";

    /// The stand-in of one program. Each call takes the next free number under `calls/` by making that directory,
    /// and records its program and arguments there, each ended by a NUL. It then answers what the files of
    /// `answers/` hold for its key: `tmux-<subcommand>` for tmux, `pgrep-<pid>` for a `pgrep -P <pid>` given its
    /// own answer, else the program's name.
    const STUB: &str = r#"#!/bin/sh
tree='@TREE@'
program='@PROGRAM@'
n=1
while ! mkdir "$tree/calls/$n" 2>/dev/null; do n=$((n + 1)); done
call="$tree/calls/$n"
{ printf '%s\0' "$program"; for word in "$@"; do printf '%s\0' "$word"; done; } >"$call/args"
: >"$call/recorded"
key=$program
[ "$program" = tmux ] && key=tmux-$3
[ "$program" = pgrep ] && [ -f "$tree/answers/pgrep-$2.code" ] && key=pgrep-$2
answer="$tree/answers/$key"
[ -f "$answer.out" ] && cat "$answer.out"
[ -f "$answer.err" ] && cat "$answer.err" >&2
[ -f "$answer.code" ] && exit "$(cat "$answer.code")"
exit 0
"#;

    /// One call a stand-in recorded.
    #[derive(Debug)]
    struct Recorded {
        /// The program, then its arguments.
        args: Vec<String>,
    }

    impl Recorded {
        /// `tmux-<subcommand>` of a tmux call, else the program.
        fn key(&self) -> String {
            match self.args[0].as_str() {
                "tmux" => format!("tmux-{}", self.args[3]),
                program => program.to_owned(),
            }
        }
    }

    struct Fixture {
        tree: TempTree,
        root: PathBuf,
    }

    fn fixture(config: &str) -> Fixture {
        let tree = TempTree::new().expect("a tree");
        for program in ["tmux", "pgrep", "ps"] {
            let script = STUB
                .replace("@TREE@", &tree.root().display().to_string())
                .replace("@PROGRAM@", program);
            tree.executable(&tree.root().join("bin").join(program), &script)
                .expect("a stand-in");
        }
        fs::create_dir(tree.root().join("answers")).expect("the answers");
        let root = WorkspaceBuilder::new(&tree)
            .config(WORKSPACE)
            .state(STATE)
            .file(CONFIG, config.as_bytes())
            .build()
            .expect("a workspace")
            .root;
        let root = fs::canonicalize(root).expect("a canonical root");
        Fixture { tree, root }
    }

    impl Fixture {
        fn answer(&self, key: &str, stdout: &str, stderr: &str, code: u8) {
            let answers = self.tree.root().join("answers");
            fs::write(answers.join(format!("{key}.out")), stdout).expect("the stdout");
            fs::write(answers.join(format!("{key}.err")), stderr).expect("the stderr");
            fs::write(answers.join(format!("{key}.code")), code.to_string()).expect("the code");
        }

        /// Has tmux list `rows`, each a session of this workspace's root and scope, or unmarked when the scope is
        /// empty.
        fn sessions(&self, rows: &[(&str, &str)]) {
            let text: String = rows
                .iter()
                .map(|(name, scope)| {
                    let root = if scope.is_empty() {
                        String::new()
                    } else {
                        self.root.display().to_string()
                    };
                    format!("{name}\t{root}\t{scope}\n")
                })
                .collect();
            self.answer("tmux-list-sessions", &text, "", 0);
        }

        fn run_under(&self, args: &[&str], env: &PinnedEnv) -> Ended {
            InProcess::new(args).cwd(&self.root).pinned(env).run()
        }

        fn run(&self, args: &[&str]) -> Ended {
            self.run_under(args, &self.tree.env())
        }

        /// The calls the stand-ins recorded since the last reading, in the order they took their numbers.
        fn calls(&self) -> Vec<Recorded> {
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
                    assert!(call.join("recorded").exists(), "call {number} is whole");
                    let entries = |name: &str| -> Vec<String> {
                        let text = fs::read_to_string(call.join(name)).expect("a record");
                        let mut entries: Vec<String> =
                            text.split('\0').map(str::to_owned).collect();
                        assert_eq!(entries.pop().as_deref(), Some(""), "{name} of {number}");
                        entries
                    };
                    let recorded = Recorded {
                        args: entries("args"),
                    };
                    fs::remove_dir_all(&call).expect("a call read");
                    recorded
                })
                .collect()
        }
    }

    #[track_caller]
    fn assert_exit(ended: &Ended, code: u8) {
        let held = match ended.termination {
            Termination::Success => 0,
            Termination::Provider(held) => held,
            ref other => panic!("{other:?}: {} {}", ended.stdout, ended.stderr),
        };
        assert_eq!(held, code, "{} {}", ended.stdout, ended.stderr);
    }

    impl Fixture {
        /// The owned session of `alpha` with the panes of `api`, `web`, and `shell`, of the pids 101 to 103, and
        /// `web` alone idle.
        fn web_idle(&self) {
            fs::create_dir_all(self.root.join("alpha")).expect("the environment");
            self.sessions(&[("winter-alpha", "alpha")]);
            self.answer("tmux-list-panes", "0.0 101\n0.1 102\n0.2 103\n", "", 0);
            self.answer("pgrep-101", "201\n", "", 0);
            self.answer("pgrep-102", "", "", 1);
            self.answer("pgrep-103", "", "", 1);
        }

        /// The panes each `send-keys` call went to.
        fn sent(&self) -> Vec<String> {
            self.calls()
                .iter()
                .filter(|call| call.key() == "tmux-send-keys")
                .map(|call| call.args[5].clone())
                .collect()
        }
    }

    #[test]
    fn a_wait_fails_naming_a_stopped_service_with_no_health_check() {
        let fixture = fixture(SERVICES);
        fixture.web_idle();

        let ended = fixture.run(&["service", "up", "alpha", "--wait", "--timeout", "1"]);

        assert_exit(&ended, 1);
        assert!(
            ended.stderr.contains("not running: alpha/web"),
            "{}",
            ended.stderr
        );
        assert!(!ended.stderr.contains("alpha/shell"), "{}", ended.stderr);
        assert!(!ended.stderr.contains("alpha/api"), "{}", ended.stderr);
        assert_no_started_notice(&ended);
    }

    #[test]
    fn a_wait_passes_a_pane_with_no_command_while_the_others_run() {
        let fixture = fixture(SERVICES);
        fixture.web_idle();
        fixture.answer("pgrep-102", "202\n", "", 0);

        let ended = fixture.run(&["service", "up", "alpha", "--wait", "--timeout", "5"]);

        assert_exit(&ended, 0);
        assert_no_started_notice(&ended);
        assert!(fixture.sent().is_empty());
    }

    #[test]
    fn a_repeated_up_launches_only_the_idle_pane_with_a_command() {
        for selection in ["alpha", "alpha/web", "alpha/*"] {
            let fixture = fixture(SERVICES);
            fixture.web_idle();

            let ended = fixture.run(&["service", "up", selection]);

            assert_exit(&ended, 0);
            assert_eq!(fixture.sent(), ["=winter-alpha:0.1"], "{selection}");
            assert!(
                ended.stderr.contains("launched in session winter-alpha"),
                "{selection}: {}",
                ended.stderr
            );
            assert!(!ended.stderr.contains("no pane"), "{}", ended.stderr);
            assert_no_started_notice(&ended);
        }
    }

    #[test]
    fn a_repeated_up_names_the_services_with_no_pane() {
        let fixture = fixture(SERVICES);
        fixture.web_idle();
        fixture.answer("tmux-list-panes", "0.1 102\n0.2 103\n", "", 0);

        let ended = fixture.run(&["service", "up", "alpha"]);

        assert_exit(&ended, 0);
        assert_eq!(fixture.sent(), ["=winter-alpha:0.1"]);
        assert!(
            ended.stderr.ends_with(
                "no pane for api in session winter-alpha\nlaunched in session winter-alpha\n"
            ),
            "{}",
            ended.stderr
        );

        // The stand-in tmux runs no launch line, so the pane shell's write on reaching `cmd` is made here.
        let marker = fixture.root.join("alpha/.winter/logs/web.launched");
        fs::write(marker, "102\n").expect("the launch marker");
        fixture.answer("pgrep-102", "202\n", "", 0);
        let again = fixture.run(&["service", "up", "alpha"]);

        assert_exit(&again, 0);
        assert!(fixture.sent().is_empty());
        assert!(
            again
                .stderr
                .ends_with("session winter-alpha is already running; no pane for api\n"),
            "{}",
            again.stderr
        );
        assert!(
            !again.stderr.contains("launched in session winter-alpha"),
            "{}",
            again.stderr
        );
    }
}

mod process_compose {
    use super::*;

    const CONFIG: &str = ".winter/config/service-process-compose/config.toml";

    /// `api` and `web` of every environment, neither with a health check.
    const SERVICES: &str = "\
[[service]]\nname = 'api'\ncmd = 'run-api'\nscope = 'project'\n\n\
[[service]]\nname = 'web'\ncmd = 'run-web'\nscope = 'project'\n";

    /// The stand-in `process-compose`, of shell builtins alone. Each call takes the next free number under `calls/`
    /// by creating that file with no clobbering, which only one of several calls at once can, and records its
    /// arguments there, each ended by a NUL. `up` leaves a file at the path after its `-u`; a `process list` call
    /// prints `list.json` of the tree, or no process when there is none, and fails when the tree holds `refused`;
    /// `version` prints a version the provider drives.
    const STUB: &str = r#"#!/bin/sh
tree='@TREE@'
n=1
set -C
while ! true 2>/dev/null >"$tree/calls/$n"; do n=$((n + 1)); done
set +C
for word in "$@"; do printf '%s\0' "$word"; done >>"$tree/calls/$n"
[ "$1" = -U ] && shift 3
case $1 in
    version) printf 'Version: v1.122.0\n' ;;
    up)
        while [ $# -gt 0 ]; do
            [ "$1" = -u ] && : >"$2"
            shift
        done
        ;;
    process)
        if [ "$2" = list ]; then
            if [ -f "$tree/refused" ]; then
                printf 'connection refused\n' >&2
                exit 1
            elif [ -f "$tree/list.json" ]; then
                while IFS= read -r line || [ -n "$line" ]; do printf '%s\n' "$line"; done <"$tree/list.json"
            else
                printf '[]\n'
            fi
        fi
        ;;
esac
exit 0
"#;

    struct Fixture {
        tree: TempTree,
        root: PathBuf,
        env: PinnedEnv,
    }

    fn fixture() -> Fixture {
        let tree = TempTree::new().expect("a tree");
        let script = STUB.replace("@TREE@", &tree.root().display().to_string());
        tree.executable(&tree.root().join("bin/process-compose"), &script)
            .expect("a stand-in");
        let runtime = tree.root().join("run");
        fs::create_dir(&runtime).expect("the runtime directory");
        let root = WorkspaceBuilder::new(&tree)
            .config(WORKSPACE)
            .state(STATE)
            .file(CONFIG, SERVICES.as_bytes())
            .build()
            .expect("a workspace")
            .root;
        let root = fs::canonicalize(root).expect("a canonical root");
        fs::create_dir(root.join("alpha")).expect("the environment");
        let mut env = tree.env();
        env.set("PATH", tree.root().join("bin").to_str().expect("UTF-8"));
        env.set("XDG_RUNTIME_DIR", runtime.to_str().expect("UTF-8"));
        Fixture { tree, root, env }
    }

    impl Fixture {
        fn run(&self, args: &[&str]) -> Ended {
            InProcess::new(args).cwd(&self.root).pinned(&self.env).run()
        }

        /// Has every `process list` call answer `api` running and `web` as `web` holds.
        fn list(&self, web: &serde_json::Value) {
            let processes = serde_json::json!([
                {"name": "api", "status": "Running", "is_ready": "-", "pid": 4242},
                web,
            ]);
            fs::write(self.tree.root().join("list.json"), processes.to_string()).expect("the list");
        }
    }

    #[test]
    fn a_wait_fails_naming_a_process_that_ended_in_failure() {
        for web in [
            serde_json::json!({"name": "web", "status": "Error", "exit_code": 1}),
            serde_json::json!({"name": "web", "status": "Completed", "exit_code": 2}),
        ] {
            let fixture = fixture();
            fixture.list(&web);

            let ended = fixture.run(&["service", "up", "alpha", "--wait", "--timeout", "1"]);

            assert_exit(&ended, 1);
            assert!(
                ended.stderr.contains("not running: alpha/web"),
                "{web}: {}",
                ended.stderr
            );
            assert!(!ended.stderr.contains("alpha/api"), "{}", ended.stderr);
            assert_no_started_notice(&ended);
        }
    }

    #[test]
    fn a_wait_passes_a_process_that_completed_with_exit_code_zero() {
        let fixture = fixture();
        fixture.list(&serde_json::json!({"name": "web", "status": "Completed", "exit_code": 0}));

        let ended = fixture.run(&["service", "up", "alpha", "--wait", "--timeout", "5"]);

        assert_exit(&ended, 0);
        assert_no_started_notice(&ended);
    }
}
