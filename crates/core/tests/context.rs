//! `context`: one topic of the compiled guidance, printed without a workspace.

use winter_workspace_core::{CommandError, ContextError, MANAGED_NAMES, Termination, safety_text};
use winter_workspace_test_support::{TempTree, WorkspaceBuilder, snapshot};

#[path = "support/in_process.rs"]
mod in_process;

use in_process::InProcess;

fn printed(args: &[&str]) -> String {
    let ended = InProcess::new(&[&["context"], args].concat()).run();
    assert!(
        matches!(ended.termination, Termination::Success),
        "{args:?}"
    );
    assert_eq!(ended.stderr, "", "{args:?}");
    ended.stdout
}

#[test]
fn no_topic_prints_the_title_of_the_root_a_blank_line_and_the_served_text() {
    let stdout = printed(&[]);

    let body = stdout
        .strip_prefix("# Workspace guidance\n\n")
        .expect("the title of root, then a blank line");
    assert!(body.starts_with(&safety_text("winter-workspace")), "{body}");
    assert!(body.ends_with('\n') && !body.ends_with("\n\n"));
}

#[test]
fn the_topics_topic_prints_the_generated_listing() {
    let stdout = printed(&["topics"]);

    assert!(stdout.contains("winter-workspace context context  The context command"));
    assert!(!stdout.contains("winter-workspace context topics  "));
    for row in stdout.lines() {
        let (command, title) = row.split_once("  ").expect("command and title");
        let id = command
            .strip_prefix("winter-workspace context ")
            .expect("topic command");
        assert!(
            printed(&[id]).starts_with(&format!("# {title}\n\n")),
            "{row}"
        );
    }
}

#[test]
fn the_json_index_lists_itself_in_markdown_but_not_in_next() {
    let index = InProcess::new(&["context", "topics", "--json"])
        .run()
        .document("topics");
    let body = index["text"].as_str().unwrap();
    assert!(body.contains("- `winter-workspace context topics` — Workspace topics\n"));
    assert!(body.contains("- `winter-workspace context context` — The context command\n"));
    let listing = printed(&["topics"]);
    let ids: Vec<_> = listing
        .lines()
        .map(|line| line.split_whitespace().nth(2).unwrap())
        .collect();
    assert_eq!(index["next"], serde_json::json!(ids));
}

#[test]
fn variables_lists_every_managed_scope_name() {
    let guide = printed(&["variables"]);
    let inventory = guide
        .split_once("## Managed scope variables")
        .expect("managed scope section")
        .1
        .split("\n## ")
        .next()
        .expect("section body");
    for name in MANAGED_NAMES {
        let entry = format!("- `{name}` ");
        assert!(
            inventory.lines().any(|line| line.starts_with(&entry)),
            "{name}"
        );
    }
}

#[test]
fn variables_is_discoverable_and_links_to_logging_and_tracing() {
    let command = "`winter-workspace context variables`";
    assert!(printed(&[]).contains(command));
    assert!(printed(&["topics"]).contains("winter-workspace context variables  "));

    let guide = InProcess::new(&["context", "variables", "--json"])
        .run()
        .document("variables");
    assert_eq!(
        guide["next"],
        serde_json::json!([
            "logging",
            "env/export",
            "guide/service-orchestration",
            "tracing"
        ])
    );
    let text = guide["text"].as_str().expect("guide body");
    for name in [
        "each fetch or push attempt",
        "on clone",
        "`RUST_LIB_BACKTRACE` takes precedence over `RUST_BACKTRACE`",
        "held for later printing use only `RUST_BACKTRACE`",
        "caller's shell cannot override either port base",
        "environment bands can override either value",
        "default 4000",
        "base_port + index * ports_per_env",
        "default stride of 20",
        "Docker, tmux and process-compose resolve status ports",
        "`env clean` also sets `LC_MESSAGES` to `C`",
        "Docker `up` and `down` generate `WSD_PORT_<NAME>` for Compose only from a decimal `WINTER_PORT_BASE`",
        "By default the dashboard uses the caller's Docker client",
        "`DOCKER_*`",
        "`DOCKER_HOST` for the daemon address), `PATH` or `HOME`",
        "disables actions, logs and resource sampling",
        "REQUEST_METHOD",
        "Trace export prefers uppercase names",
        "prefers lowercase names",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
        "NO_COLOR",
        "TZ",
        "WINTER_LOG_LEVEL",
        "WINTER_GIT_TIMEOUT_S",
        "`env show` and `env reset` remove `GIT_CONFIG`",
        "`GIT_DIR`",
        "`GIT_WORK_TREE`",
        "`GIT_INDEX_FILE`",
        "`GIT_OPTIONAL_LOCKS`",
        "`GIT_TERMINAL_PROMPT`",
        "WINTER_INVOKED_AS",
        "WINTER_INVOCATION_CWD",
        "WINTER_NESTED_CHAIN",
        "WSD_UP_POLL_INTERVAL",
        "WINTER_OTEL_EXPORTER_OTLP_ENDPOINT",
        "WINTER_OTEL_EXPORTER_OTLP_HEADERS",
        "WINTER_LAUNCH_TIME",
    ] {
        assert!(text.contains(name), "missing {name}");
    }
}

#[test]
fn env_clean_distinguishes_the_initial_check_from_the_report() {
    let text = printed(&["env/clean"]);
    assert!(text.contains("only the confirmation prompt shows the initial listing"));
    assert!(text.contains("revisits every worktree"));
    assert!(text.contains("reports the second listing when there is one"));
}

#[test]
fn the_context_topic_prints_only_itself() {
    let stdout = printed(&["context"]);

    assert!(stdout.starts_with("# The context command\n\n"), "{stdout}");
    assert!(stdout.contains("winter:/workspace/<id>"), "{stdout}");
    assert!(!stdout.contains("Workspace safety"), "{stdout}");
}

#[test]
fn a_text_that_ends_with_a_line_break_is_followed_by_no_second_one() {
    let stdout = printed(&["safety"]);

    assert_eq!(
        stdout,
        format!(
            "# Workspace safety rules\n\n{}",
            safety_text("winter-workspace")
        )
    );
    assert!(!stdout.ends_with("\n\n"));
}

#[test]
fn the_dashboard_topic_names_what_the_next_refresh_and_what_a_restart_reads() {
    let stdout = printed(&["dashboard"]);

    assert!(
        stdout.starts_with("# The terminal dashboard\n\n"),
        "{stdout}"
    );
    assert!(
        stdout.contains("`[keybindings]` can change those actions"),
        "{stdout}"
    );
    assert!(
        stdout.contains("binding is native only when its key occurs nowhere"),
        "{stdout}"
    );
    assert!(
        stdout.contains("takes precedence over a conflicting native binding"),
        "{stdout}"
    );
    assert!(
        stdout.contains("including a non-prefix position, the single-key action is instead dispatched before screen navigation"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Sequence prefixes are also matched before screen keys"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("applies no `[keybindings]` table"),
        "{stdout}"
    );
    let (_, workspace) = stdout.split_once("### Workspace").expect("the section");
    let (workspace, _) = workspace
        .split_once("### Environment")
        .expect("the next section");
    assert!(
        workspace.contains("In older versions `M` opened Agent Matrix. Use `3` now"),
        "{workspace}"
    );
    let (_, history) = stdout.split_once("### Diagnostics").expect("the section");
    let (history, _) = history.split_once("## Layouts").expect("the next section");
    assert!(
        history.contains("recorded in history without a notice"),
        "{history}"
    );
    let (_, freshness) = stdout.split_once("## Freshness").expect("the section");
    let (next, restart) = freshness
        .split_once("only when the dashboard is started again")
        .expect("the two lists");
    assert!(next.contains("take effect at the next refresh"), "{next}");
    for setting in [
        "[[project_repository]]",
        "[[standalone_repository]]",
        "main_branch",
        "pinned",
        "Environments created or destroyed",
        "Service status and repository badges refresh independently",
    ] {
        assert!(next.contains(setting), "{setting}: {next}");
    }
    for setting in [
        "[tui.dashboard] layout",
        "[keybindings]",
        "environment and repository drilldowns",
    ] {
        assert!(restart.contains(setting), "{setting}: {restart}");
    }
    assert!(
        restart.contains("the keymap is loaded at launch, not rebuilt by a refresh"),
        "{restart}"
    );
}

#[test]
fn the_dashboard_topic_serves_agent_view_navigation_refresh_and_init_guidance() {
    let stdout = printed(&["dashboard"]);
    let (_, agent) = stdout.split_once("### Agent view").expect("agent view");
    let (agent, _) = agent.split_once("### Diagnostics").expect("next section");
    for text in [
        "`winter-workspace inspect agents`",
        "`[stale]` or `[missing]`",
        "`r` reread",
        "`I` runs `winter-workspace setup` with no arguments",
        "non-interactive",
        "empty stdin and `GIT_TERMINAL_PROMPT=0`",
        "waits for the run to finish",
        "load error",
        "Switching tabs leaves the run active",
        "scroll the page vertically",
        "pan them horizontally",
        "`q` quits",
    ] {
        assert!(agent.contains(text), "{text}: {agent}");
    }
}

#[test]
fn json_is_one_document_whose_text_is_the_served_text_and_whose_next_is_the_references_in_order() {
    let document = InProcess::new(&["context", "safety", "--json"])
        .run()
        .document("safety");

    assert_eq!(document["id"], "safety");
    assert_eq!(document["title"], "Workspace safety rules");
    assert_eq!(document["text"], safety_text("winter-workspace"));
    assert_eq!(document["next"], serde_json::json!(["root", "topics"]));

    let root = InProcess::new(&["context", "--json"])
        .run()
        .document("root");
    assert_eq!(root["id"], "root");
    let next: Vec<&str> = root["next"]
        .as_array()
        .expect("an array")
        .iter()
        .map(|id| id.as_str().expect("a string"))
        .collect();
    assert_eq!(next[..2], ["topics", "context"]);
    let human = printed(&[]);
    assert_eq!(
        human,
        format!("# Workspace guidance\n\n{}", root["text"].as_str().unwrap())
    );
}

#[test]
fn an_unknown_topic_ends_as_a_context_error_with_nothing_on_stdout() {
    for id in [
        "Context",
        "ROOT",
        "context/",
        "../x",
        "",
        "workspace/context",
        "ws",
        "ws/index",
        "agents",
        "graph",
        "space",
        "clean",
        "setup/walkthrough",
    ] {
        for json in [false, true] {
            let mut args = vec!["context", id];
            if json {
                args.push("--json");
            }
            let ended = InProcess::new(&args).run();

            assert_eq!(ended.stdout, "", "{args:?}");
            assert_eq!(ended.termination.exit_code(), 1, "{args:?}");
            let Termination::Command(error) = ended.termination else {
                panic!("{args:?}: not a command error");
            };
            let message = error.to_string();
            let CommandError::Context(ContextError::UnknownTopic { id: named, .. }) = *error else {
                panic!("{args:?}: not a context error");
            };
            assert_eq!(named, id);
            assert!(
                message.contains("\nUsage: winter-workspace context "),
                "{message}"
            );
            assert!(
                message.ends_with("For help, run 'winter-workspace context --help'."),
                "{message}"
            );
            assert!(message.contains(&format!("'{id}'")), "{message}");
            assert!(
                message.contains("`winter-workspace context topics`"),
                "{message}"
            );
        }
    }
}

#[test]
fn a_workspace_whose_configuration_does_not_parse_changes_nothing_and_prints_the_same_text() {
    let outside = printed(&["safety"]);
    let tree = TempTree::new().expect("a tree");
    let root = WorkspaceBuilder::new(&tree)
        .config("this is = = not toml\n[")
        .build()
        .expect("a workspace")
        .root;
    let before = snapshot(&root);

    let ended = InProcess::new(&["context", "safety"]).cwd(&root).run();

    assert!(matches!(ended.termination, Termination::Success));
    assert_eq!(ended.stdout, outside);
    assert_eq!(ended.stderr, "");
    assert_eq!(snapshot(&root), before);
}

#[test]
fn the_guide_topic_lists_exactly_its_five_leaves() {
    let document = InProcess::new(&["context", "guide", "--json"])
        .run()
        .document("guide");

    assert_eq!(
        document["next"],
        serde_json::json!([
            "guide/walkthrough",
            "guide/contributing",
            "guide/project-setup",
            "guide/service-discovery",
            "guide/service-orchestration"
        ])
    );
}

#[test]
fn the_walkthrough_names_init_then_repo_add_then_setup() {
    let stdout = printed(&["guide/walkthrough"]);

    let at = |command: &str| {
        stdout
            .find(&format!("`winter-workspace {command}"))
            .unwrap_or_else(|| panic!("no {command}"))
    };
    let (init, add, reconcile) = (at("init`"), at("repo add "), at("setup`"));
    assert!(init < add && add < reconcile, "{init} {add} {reconcile}");
}

#[test]
fn the_walkthrough_refers_to_service_discovery_where_it_records_the_services() {
    let stdout = printed(&["guide/walkthrough"]);

    let (_, step) = stdout
        .split_once("Record the application's services")
        .expect("the step that records the services");
    let step = step.split("\n## ").next().expect("the step's body");
    assert!(
        step.contains("`winter-workspace context guide/service-discovery`"),
        "{step}"
    );
}

/// The lines of `guide/service-orchestration` that are the entry of `backend`.
fn backend_lines(backend: &str) -> Vec<String> {
    let entry = format!("- `{backend}`:");
    printed(&["guide/service-orchestration"])
        .lines()
        .filter(|line| line.starts_with(&entry))
        .map(str::to_owned)
        .collect()
}

#[test]
fn service_orchestration_describes_the_docker_provider() {
    let stdout = printed(&["guide/service-orchestration"]);

    assert!(stdout.contains("## Docker"), "{stdout}");
    assert!(
        stdout.contains(".winter/config/service-docker/config.toml"),
        "{stdout}"
    );
    assert!(stdout.contains("WSD_PORT_<NAME>"), "{stdout}");
    assert!(stdout.contains("WSD_UP_POLL_INTERVAL"), "{stdout}");
    assert!(!stdout.contains("does not yet hold docker"), "{stdout}");
}

#[test]
fn service_orchestration_describes_the_process_compose_provider() {
    let stdout = printed(&["guide/service-orchestration"]);

    assert_eq!(
        backend_lines("process-compose"),
        ["- `process-compose`: this build holds this backend; see process-compose, below."]
    );
    assert!(stdout.contains("## process-compose"), "{stdout}");
    assert!(
        stdout.contains(".winter/config/service-process-compose/config.toml"),
        "{stdout}"
    );
    assert!(stdout.contains("1.122.0"), "{stdout}");
    assert!(
        !stdout
            .lines()
            .any(|line| line.contains("process-compose") && line.contains("does not yet hold")),
        "{stdout}"
    );
}

#[test]
fn service_orchestration_describes_the_tmux_provider() {
    let stdout = printed(&["guide/service-orchestration"]);

    assert_eq!(
        backend_lines("tmux"),
        [
            "- `tmux`: this build holds this backend; `.winter/config/service-tmux/config.toml` activates it; see tmux, below."
        ]
    );
    assert!(stdout.contains("## tmux"), "{stdout}");
    assert!(
        stdout.contains(".winter/config/service-tmux/config.toml"),
        "{stdout}"
    );
    assert!(
        stdout.contains("tmux -L winter attach -t '=<session>:'"),
        "{stdout}"
    );
    assert!(
        !stdout
            .lines()
            .any(|line| line.contains("tmux") && line.contains("does not yet hold")),
        "{stdout}"
    );
}

#[test]
fn the_service_topics_say_docker_process_compose_and_tmux_are_built_in() {
    for topic in [
        "service/up",
        "service/down",
        "service/status",
        "service/restart",
        "service/logs",
    ] {
        let stdout = printed(&[topic]);
        let flat = stdout.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains("Docker, process-compose, and tmux are the providers built in"),
            "{topic}: {stdout}"
        );
        assert!(
            flat.contains("`.winter/config/service-process-compose/config.toml`"),
            "{topic}: {stdout}"
        );
        assert!(!flat.contains("activates nothing"), "{topic}");
    }
}

#[test]
fn the_setup_topic_names_the_context_file_its_adoption_mode_and_the_legacy_file() {
    let stdout = printed(&["setup"]);

    for name in ["AGENTS.winter.md", "adopt_extensions", "CLAUDE.winter.md"] {
        assert!(stdout.contains(name), "{name}: {stdout}");
    }
}

#[test]
fn the_prune_topic_names_the_declared_excludes() {
    let stdout = printed(&["prune"]);

    assert!(stdout.contains("[excludes]"), "{stdout}");
}

#[test]
fn a_topic_and_its_refusal_name_the_invoked_program() {
    let served = InProcess::new(&["context"])
        .invoked("other workspace")
        .run();
    served.assert_success("root");
    assert!(
        served.stdout.contains("`other workspace context topics`"),
        "{}",
        served.stdout
    );
    assert!(!served.stdout.contains("%program%"), "{}", served.stdout);

    let json = InProcess::new(&["context", "setup", "--json"])
        .invoked("other workspace")
        .run();
    let text = json.document("setup")["text"].as_str().unwrap().to_owned();
    assert!(text.contains("`other workspace setup`"), "{text}");

    let refused = InProcess::new(&["context", "nowhere"])
        .invoked("other workspace")
        .run();
    assert!(
        refused
            .termination
            .diagnostic()
            .unwrap()
            .contains("`other workspace context topics`")
    );
}
