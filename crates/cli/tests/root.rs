//! The root of the command tree, as the built binary answers it: streams and exit codes of a real process.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::Path;

use winter_workspace_test_support::{Exit, Observation, TempTree, WorkspaceBuilder, invoke};

/// Runs the built binary with `args` in an isolated tree and returns its two streams as text with its exit.
fn run(args: &[&str]) -> (String, String, Exit) {
    run_with(args.iter().map(Into::into).collect(), &[])
}

/// Runs the built binary with `args` in an isolated tree, with `variables` added to the pinned environment,
/// and returns its two streams as text with its exit.
fn run_with(args: Vec<OsString>, variables: &[(&str, &str)]) -> (String, String, Exit) {
    let tree = TempTree::new().expect("an isolated tree");
    let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
    invocation.args = args;
    for (key, value) in variables {
        invocation.env.set(key, value);
    }
    let Observation {
        stdout,
        stderr,
        exit,
    } = invoke(invocation).expect("the binary runs to its end");
    (
        String::from_utf8(stdout).expect("UTF-8 on stdout"),
        String::from_utf8(stderr).expect("UTF-8 on stderr"),
        exit,
    )
}

#[test]
fn version_prints_the_program_and_its_version_on_stdout() {
    let (stdout, stderr, exit) = run(&["--version"]);

    assert_eq!(
        stdout,
        concat!("winter-workspace ", env!("CARGO_PKG_VERSION"), "\n")
    );
    assert_eq!(stderr, "");
    assert_eq!(exit, Exit::Code(0));
}

#[test]
fn help_prints_on_stdout_alone_and_succeeds() {
    for path in [
        &[][..],
        &["env"],
        &["env", "index"],
        &["standalone", "freeze"],
        &["provision", "clean"],
    ] {
        let long: Vec<_> = path.iter().copied().chain(["--help"]).collect();
        let short: Vec<_> = path.iter().copied().chain(["-h"]).collect();
        let named: Vec<_> = ["help"].into_iter().chain(path.iter().copied()).collect();
        let (stdout, stderr, exit) = run(&long);
        let program = ["winter-workspace"]
            .into_iter()
            .chain(path.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(stdout.contains(&program), "{long:?}: {stdout}");
        assert_eq!(stderr, "", "{long:?}");
        assert_eq!(exit, Exit::Code(0), "{long:?}");
        assert_eq!(
            run(&short),
            (stdout.clone(), String::new(), Exit::Code(0)),
            "{short:?}"
        );
        assert_eq!(
            run(&named),
            (stdout, String::new(), Exit::Code(0)),
            "{named:?}"
        );
    }
}

#[test]
fn retired_command_paths_are_usage_errors_even_when_asking_for_help() {
    for path in [
        &["ws", "status"][..],
        &["ws", "init"],
        &["clean"],
        &["graph"],
        &["agents"],
        &["space"],
        &["env", "workspace"],
    ] {
        let args: Vec<_> = path.iter().copied().chain(["--help"]).collect();
        let (stdout, stderr, exit) = run(&args);
        assert_eq!(exit, Exit::Code(2), "{args:?}: {stdout}{stderr}");
        assert!(stdout.is_empty(), "{args:?}: {stdout}");
        assert!(stderr.contains("Usage:"), "{args:?}: {stderr}");
    }
}

#[test]
fn provision_clean_refuses_a_missing_confirmation_and_points_to_its_own_help() {
    let (stdout, stderr, exit) = run(&["provision", "clean", "beta"]);

    assert_eq!(stdout, "");
    assert!(
        stderr.contains("provision clean needs --yes or --dry-run"),
        "{stderr}"
    );
    assert!(
        stderr.contains("winter-workspace provision clean --help"),
        "{stderr}"
    );
    assert_eq!(exit, Exit::Code(2));
}

#[test]
fn service_help_lists_up_and_down_with_their_aliases() {
    let (help, stderr, exit) = run(&["help", "service"]);

    assert_eq!(stderr, "");
    assert_eq!(exit, Exit::Code(0));
    let commands: Vec<_> = help
        .lines()
        .skip_while(|line| *line != "Commands:")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .map(str::trim_start)
        .collect();
    for (name, alias) in [("up", "start"), ("down", "stop")] {
        let line = commands
            .iter()
            .find(|line| line.split_whitespace().next() == Some(name))
            .unwrap_or_else(|| panic!("{name}: {help}"));
        assert!(line.contains(&format!("[aliases: {alias}]")), "{line}");
        assert!(
            commands
                .iter()
                .all(|line| line.split_whitespace().next() != Some(alias)),
            "{help}"
        );
    }
}

#[test]
fn no_argument_prints_the_help_on_stderr_and_exits_2() {
    let (help, _, _) = run(&["--help"]);

    let (stdout, stderr, exit) = run(&[]);

    assert_eq!(stdout, "");
    assert_eq!(stderr, help);
    assert_eq!(exit, Exit::Code(2));
}

#[test]
fn an_unknown_option_exits_2_and_names_the_option_on_stderr_alone() {
    let (stdout, stderr, exit) = run(&["--nope"]);

    assert_eq!(stdout, "");
    assert!(stderr.contains("--nope"), "{stderr}");
    assert_eq!(exit, Exit::Code(2));
}

#[test]
fn an_unknown_command_exits_2_with_a_diagnostic_of_at_least_three_lines_on_stderr_alone() {
    let (stdout, stderr, exit) = run(&["nope"]);

    assert_eq!(stdout, "");
    assert!(stderr.lines().count() >= 3, "{stderr}");
    assert!(stderr.contains("nope"), "{stderr}");
    assert!(stderr.contains("winter-workspace --help"), "{stderr}");
    assert_eq!(exit, Exit::Code(2));
}

#[test]
fn an_argument_that_is_not_utf_8_exits_2_with_its_diagnostic_on_stderr_alone() {
    for args in [
        vec![OsString::from_vec(b"na\xffme".to_vec())],
        vec![
            "env".into(),
            "index".into(),
            OsString::from_vec(b"na\xffme".to_vec()),
        ],
        vec!["--help".into(), OsString::from_vec(b"na\xffme".to_vec())],
    ] {
        let line = format!("{args:?}");

        let (stdout, stderr, exit) = run_with(args, &[]);

        assert_eq!(stdout, "", "{line}");
        assert!(stderr.contains("na\u{fffd}me"), "{line}: {stderr}");
        assert_eq!(exit, Exit::Code(2), "{line}");
    }
}

#[test]
fn help_is_the_same_bytes_at_every_terminal_width_and_no_line_is_longer_than_100_columns() {
    let (narrow, _, narrow_exit) = run_with(vec!["--help".into()], &[("COLUMNS", "40")]);
    let (wide, _, wide_exit) = run_with(vec!["--help".into()], &[("COLUMNS", "200")]);

    assert_eq!(narrow_exit, Exit::Code(0));
    assert_eq!(wide_exit, Exit::Code(0));
    assert_eq!(narrow, wide);
    for line in narrow.lines() {
        assert!(line.chars().count() <= 100, "{line:?}");
    }
}

#[test]
fn no_help_names_the_variables_the_guides_cover() {
    let (help, _, _) = run(&["--help"]);
    let (_, bare_root, bare_root_exit) = run(&[]);

    assert_eq!(bare_root_exit, Exit::Code(2));
    assert_eq!(bare_root, help);
    for args in [
        &["--help"][..],
        &["env", "--help"],
        &["env", "index", "--help"],
    ] {
        let (stdout, stderr, exit) = run(args);

        assert_eq!(exit, Exit::Code(0), "{args:?}");
        assert_eq!(stderr, "", "{args:?}");
        for word in ["WINTER_OTEL_EXPORTER_OTLP_ENDPOINT", "WINTER_LOG_LEVEL"] {
            assert!(!stdout.contains(word), "{args:?}: {word}: {stdout}");
        }
    }
}

/// Runs the built binary with `options` before `env index feature-x --json`, and `variables` added to the pinned
/// environment, in a workspace of an isolated tree that holds the name.
fn index_run(options: &[&str], variables: &[(&str, &str)]) -> (String, String, Exit) {
    let tree = TempTree::new().expect("an isolated tree");
    let workspace = WorkspaceBuilder::new(&tree)
        .config("# workspace\n")
        .state("[env_index]\nfeature-x = 15\n")
        .build()
        .expect("a workspace");
    let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
    invocation.cwd = workspace.root;
    invocation.args = options
        .iter()
        .chain(&["env", "index", "feature-x", "--json"])
        .map(Into::into)
        .collect();
    for (key, value) in variables {
        invocation.env.set(key, value);
    }
    let Observation {
        stdout,
        stderr,
        exit,
    } = invoke(invocation).expect("the binary runs to its end");
    (
        String::from_utf8(stdout).expect("UTF-8 on stdout"),
        String::from_utf8(stderr).expect("UTF-8 on stderr"),
        exit,
    )
}

#[test]
fn a_logging_switch_writes_its_record_on_stderr_and_leaves_the_document_on_stdout_as_it_was() {
    let (plain, plain_stderr, plain_exit) = index_run(&[], &[]);

    assert_eq!(plain_exit, Exit::Code(0));
    assert_eq!(plain_stderr, "");
    assert_eq!(plain.lines().count(), 1, "{plain:?}");
    assert!(
        plain.starts_with('{') && plain.ends_with("}\n"),
        "{plain:?}"
    );
    assert!(plain.contains("feature-x"), "{plain:?}");

    for (options, variables) in [
        (&["-v"][..], &[][..]),
        (&["--verbose"], &[]),
        (&[], &[("WINTER_LOG_LEVEL", "DEBUG")]),
        (&["-v"], &[("WINTER_LOG_LEVEL", "ERROR")]),
    ] {
        let line = format!("{options:?} under {variables:?}");

        let (stdout, stderr, exit) = index_run(options, variables);

        assert_eq!(exit, Exit::Code(0), "{line}");
        assert_eq!(stdout, plain, "{line}");
        assert_eq!(stderr.lines().count(), 1, "{line}: {stderr:?}");
        assert!(stderr.ends_with('\n'), "{line}: {stderr:?}");
        assert!(stderr.contains("env index"), "{line}: {stderr:?}");
    }
}

#[test]
fn a_command_that_needs_a_workspace_exits_1_with_nothing_on_stdout_outside_any_workspace() {
    let (stdout, stderr, exit) = run(&["env", "index", "feature-x"]);

    assert_eq!(stdout, "");
    assert!(stderr.starts_with("error: "), "{stderr}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert_eq!(exit, Exit::Code(1));
}

#[test]
fn a_close_guide_miss_keeps_the_topic_exit_and_suggests_a_working_id() {
    let (stdout, stderr, exit) = run(&["context", "loggign"]);
    assert_eq!((stdout.as_str(), exit), ("", Exit::Code(1)));
    assert!(stderr.contains("tip: did you mean 'logging'?"), "{stderr}");
    let (guide, err, exit) = run(&["context", "logging"]);
    assert_eq!((err.as_str(), exit), ("", Exit::Code(0)));
    assert!(guide.starts_with("# Log records"));
}

#[test]
fn context_prints_the_root_with_no_workspace_and_an_unknown_topic_fails_on_stderr_alone() {
    let (stdout, stderr, exit) = run(&["context"]);

    assert!(stdout.starts_with("# Workspace guidance\n\n"), "{stdout}");
    assert_eq!(stderr, "");
    assert_eq!(exit, Exit::Code(0));

    let (stdout, stderr, exit) = run(&["context", "no/such-topic"]);

    assert_eq!(stdout, "");
    assert!(stderr.contains("no/such-topic"), "{stderr}");
    assert!(
        stderr.contains("winter-workspace context topics"),
        "{stderr}"
    );
    assert_eq!(exit, Exit::Code(1));
}

#[test]
fn provision_suggests_only_close_scopes_and_preserves_the_handler_name() {
    let tree = TempTree::new().expect("an isolated tree");
    let workspace = WorkspaceBuilder::new(&tree)
        .config("# workspace\n")
        .state("[env_index]\nbeta = 1\n")
        .build()
        .expect("a workspace");
    std::fs::create_dir(workspace.root.join("beta")).unwrap();
    for command in [&["provision"][..], &["provision", "clean"]] {
        for (scope, correction) in [
            ("worksapce", Some("workspace")),
            ("feautre", Some("feature")),
            ("worktere", Some("worktree")),
            ("infra", None),
        ] {
            let selector = format!("{scope}.db.primary");
            let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
            invocation.cwd = workspace.root.clone();
            invocation.args = command
                .iter()
                .chain(&["beta", "--name", &selector, "--dry-run"])
                .map(Into::into)
                .collect();
            let observed = invoke(invocation).expect("provision runs");
            let tip = correction.map_or_else(String::new, |scope| {
                format!("tip: did you mean '{scope}.db.primary'?\n")
            });
            assert_eq!(observed.exit, Exit::Code(1), "{observed:?}");
            assert!(observed.stdout.is_empty(), "{observed:?}");
            assert_eq!(
                String::from_utf8(observed.stderr).unwrap(),
                format!(
                    "error: invalid --name '{selector}': unknown scope '{scope}'; expected workspace, feature, or worktree\n{tip}"
                )
            );
        }
    }
}

#[test]
fn repository_and_ref_typos_suggest_the_complete_argument_without_acting() {
    let tree = TempTree::new().expect("an isolated tree");
    let workspace = WorkspaceBuilder::new(&tree)
        .config("main_branch = 'main'\n[[project_repository]]\nname = 'api'\n")
        .seeded_project("api", &["alpha"])
        .build()
        .expect("a project worktree");
    let run = |args: &[&str]| {
        let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
        invocation.cwd = workspace.root.clone();
        invocation.args = args.iter().map(Into::into).collect();
        invoke(invocation).expect("the binary runs")
    };
    for (args, typed, corrected) in [
        (
            &["repo", "remove", "proejct/api"][..],
            "proejct/api",
            "project/api",
        ),
        (
            &["repo", "remove", "standlaone/tools"],
            "standlaone/tools",
            "standalone/tools",
        ),
        (
            &["reset", "alpha", "{mian}", "--hard", "--dry-run"],
            "{mian}",
            "{main}",
        ),
        (
            &["checkout", "alpha", "feature/{mian}"],
            "feature/{mian}",
            "feature/{main}",
        ),
    ] {
        let observed = run(args);
        assert_eq!(observed.exit, Exit::Code(1), "{observed:?}");
        assert!(observed.stdout.is_empty(), "{observed:?}");
        let error = String::from_utf8(observed.stderr).unwrap();
        assert!(
            error.starts_with("error: ") && error.contains(&format!("'{typed}'")),
            "{error}"
        );
        assert_eq!(
            error.lines().skip(1).collect::<Vec<_>>(),
            [format!("tip: did you mean '{corrected}'?")]
        );
    }
    let preview = run(&["reset", "alpha", "{main}", "--hard", "--dry-run"]);
    assert_eq!(preview.exit, Exit::Code(0), "{preview:?}");
}

#[test]
fn lookup_typos_suggest_only_values_in_the_selected_scope_or_catalog() {
    let tree = TempTree::new().unwrap();
    let shared = "[[project_repository]]\nurl = 'https://fixture.invalid/web.git'\n";
    let local = "[[project_repository]]\nname = 'wet'\nurl = 'https://fixture.invalid/other.git'\n";
    let workspace = WorkspaceBuilder::new(&tree)
        .config(shared)
        .local_config(local)
        .state("[env_index]\nalpha = 1\n")
        .build()
        .unwrap();
    let run = |args: &[&str]| {
        let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
        invocation.cwd = workspace.root.clone();
        invocation.args = args.iter().map(Into::into).collect();
        invoke(invocation).unwrap()
    };
    for (args, typed, expected) in [
        (
            &["env", "export", "workspcae"][..],
            "workspcae",
            Some("workspace"),
        ),
        (&["env", "export", "aplha"], "aplha", Some("alpha")),
        (&["env", "export", "missing"], "missing", None),
        (
            &["repo", "remove", "project/wei"],
            "project/wei",
            Some("project/web"),
        ),
        (
            &["repo", "remove", "project/wei", "--local"],
            "project/wei",
            Some("project/wet"),
        ),
        (
            &["repo", "remove", "standalone/wei"],
            "standalone/wei",
            None,
        ),
        (
            &["repo", "remove", "project/missing"],
            "project/missing",
            None,
        ),
    ] {
        let output = run(args);
        assert_eq!(output.exit, Exit::Code(1), "{output:?}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        let mut lines = stderr.lines();
        let first = lines.next().unwrap();
        assert!(
            first.starts_with("error: ") && first.contains(&format!("'{typed}'")),
            "{stderr}"
        );
        assert_eq!(
            lines.collect::<Vec<_>>(),
            expected
                .map(|value| format!("tip: did you mean '{value}'?"))
                .into_iter()
                .collect::<Vec<_>>(),
            "{stderr}"
        );
    }
    for (file, text) in [("config.toml", shared), ("config.local.toml", local)] {
        assert_eq!(
            std::fs::read_to_string(workspace.root.join(".winter").join(file)).unwrap(),
            text
        );
    }
    for scope in ["workspace", "alpha"] {
        let output = run(&["env", "export", scope]);
        assert_eq!(output.exit, Exit::Code(0), "{output:?}");
    }
}

#[test]
fn provision_suggests_only_handlers_in_the_requested_scope_and_stage() {
    let tree = TempTree::new().unwrap();
    let workspace = WorkspaceBuilder::new(&tree)
        .config(include_str!(
            "../../../scenarios/provision/name-feature/files/.winter/config.toml"
        ))
        .state("[env_index]\nalpha = 1\n")
        .build()
        .unwrap();
    std::fs::create_dir(workspace.root.join("alpha")).unwrap();
    for command in [&["provision"][..], &["provision", "clean"]] {
        let run = |selector: &str, stage: &str| {
            let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
            invocation.cwd = workspace.root.clone();
            invocation.args = command
                .iter()
                .chain(&["alpha", "--dry-run", "--name", selector, "--stage", stage])
                .map(Into::into)
                .collect();
            invoke(invocation).unwrap()
        };
        for (typed, stage, close) in [
            ("feature.cahce", "resource", true),
            ("feature.cahce", "data", false),
            ("worktree.cahce", "resource", false),
            ("feature.unrelated", "resource", false),
        ] {
            let output = run(typed, stage);
            assert_eq!(output.exit, Exit::Code(1), "{output:?}");
            assert!(output.stdout.is_empty());
            let error = String::from_utf8(output.stderr).unwrap();
            assert!(
                error.starts_with(&format!("error: --name '{typed}' matches nothing")),
                "{error}"
            );
            assert_eq!(
                error.lines().nth(1),
                close.then_some("tip: did you mean 'feature.cache'?"),
                "{error}"
            );
        }
        let preview = run("feature.cache", "resource");
        assert_eq!(preview.exit, Exit::Code(0), "{preview:?}");
    }
}

#[test]
fn following_a_clean_correction_preserves_the_repository_selector() {
    let tree = TempTree::new().unwrap();
    let workspace = WorkspaceBuilder::new(&tree)
        .config("main_branch = 'main'\n[[project_repository]]\nname = 'api'\n[[project_repository]]\nname = 'web'\n")
        .state("[env_index]\nalpha = 1\n")
        .seeded_project("api", &["alpha"])
        .seeded_project("web", &["alpha"])
        .build().unwrap();
    for repo in ["api", "web"] {
        std::fs::write(
            workspace.root.join("alpha").join(repo).join("scratch"),
            repo,
        )
        .unwrap();
    }
    let preview = |pattern: &str| {
        let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
        invocation.cwd = workspace.root.clone();
        invocation.args = ["env", "clean", pattern, "--dry-run"]
            .into_iter()
            .map(Into::into)
            .collect();
        invoke(invocation).unwrap()
    };
    for (suffix, both) in [("/api", false), ("/a*", false), ("/*", true), ("", true)] {
        let refused = preview(&format!("aplha{suffix}"));
        assert_eq!(refused.exit, Exit::Code(1), "{refused:?}");
        assert!(refused.stdout.is_empty());
        let error = String::from_utf8(refused.stderr).unwrap();
        let correction = error
            .lines()
            .nth(1)
            .and_then(|tip| tip.strip_prefix("tip: did you mean '"))
            .and_then(|text| text.strip_suffix("'?"))
            .expect("a single suggested argument");
        assert_eq!(correction, format!("alpha{suffix}"));
        let corrected = preview(correction);
        assert_eq!(corrected.exit, Exit::Code(0), "{corrected:?}");
        let output = String::from_utf8(corrected.stdout).unwrap();
        assert!(output.contains("alpha/api (1)"), "{output}");
        assert_eq!(output.contains("alpha/web (1)"), both, "{output}");
        let count = if both { 2 } else { 1 };
        assert!(
            output.contains(&format!(
                "would remove {count} path(s) from {count} worktree(s)"
            )),
            "{output}"
        );
    }
    for repo in ["api", "web"] {
        assert_eq!(
            std::fs::read_to_string(workspace.root.join("alpha").join(repo).join("scratch"))
                .unwrap(),
            repo
        );
    }
}
