//! The name the program goes by in what it prints: the value of `WINTER_INVOKED_AS` when it is set and not
//! empty, else `winter-workspace`; and the launcher's form in the committed `AGENTS.md`, however it was invoked.

use std::fs;
use std::path::Path;

use winter_workspace_test_support::{
    CommitSpec, Exit, Observation, TempTree, WorkspaceBuilder, invoke,
};

/// Runs the built binary with `args` in `tree`, with `WINTER_INVOKED_AS` set to `invoked_as` when it is given,
/// and returns its two streams as text with its exit.
fn run_in(tree: &TempTree, args: &[&str], invoked_as: Option<&str>) -> (String, String, Exit) {
    let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
    invocation.args = args.iter().map(Into::into).collect();
    if let Some(value) = invoked_as {
        invocation.env.set("WINTER_INVOKED_AS", value);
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

fn run(args: &[&str], invoked_as: Option<&str>) -> (String, String, Exit) {
    run_in(
        &TempTree::new().expect("an isolated tree"),
        args,
        invoked_as,
    )
}

#[test]
fn help_flag_corrections_are_valid_only_for_an_isolated_flag() {
    for (typo, flag) in [("--hlep", "--help"), ("-H", "-h")] {
        let (out, error, exit) = run(&["help", typo], None);
        assert_eq!((out.as_str(), exit), ("", Exit::Code(2)));
        assert!(
            error.contains(&format!("tip: did you mean '{flag}'?")),
            "{error}"
        );
        let (help, err, exit) = run(&["help", flag], None);
        assert_eq!((err.as_str(), exit), ("", Exit::Code(0)));
        assert_eq!(help, run(&["help", "help"], None).0);
        for args in [["help", typo, "env"], ["help", "env", typo]] {
            let (out, error, exit) = run(&args, None);
            assert_eq!((out.as_str(), exit), ("", Exit::Code(2)));
            assert!(error.contains(typo) && !error.contains("tip:"), "{error}");
        }
    }
}

#[test]
fn help_at_every_level_names_the_invoked_program() {
    for name in ["winter workspace", "other workspace"] {
        for path in [
            &["--help"][..],
            &["env", "--help"],
            &["env", "create", "--help"],
        ] {
            let (stdout, stderr, exit) = run(path, Some(name));

            let words = path[..path.len() - 1].join(" ");
            let usage = format!("Usage: {name} {words}").trim_end().to_owned();
            assert!(stdout.contains(&usage), "{name} {path:?}: {stdout}");
            assert!(
                !stdout.contains("winter-workspace "),
                "{name} {path:?}: {stdout}"
            );
            assert_eq!((stderr.as_str(), exit), ("", Exit::Code(0)), "{path:?}");
        }
    }
}

#[test]
fn guidance_names_the_invoked_program() {
    let (stdout, _, exit) = run(&["context"], Some("winter workspace"));

    assert_eq!(exit, Exit::Code(0));
    assert!(
        stdout.contains("`winter workspace env create <env>`"),
        "{stdout}"
    );
    assert!(
        stdout.contains("`winter workspace context topics`"),
        "{stdout}"
    );
    assert!(
        !stdout.contains("winter-workspace ") && !stdout.contains("%program%"),
        "{stdout}"
    );
}

#[test]
fn an_error_names_the_invoked_program() {
    let (stdout, stderr, exit) = run(&["context", "nowhere"], Some("other workspace"));

    assert_eq!((stdout.as_str(), exit), ("", Exit::Code(1)));
    assert!(
        stderr.contains("`other workspace context topics` lists the other guides"),
        "{stderr}"
    );
}

#[test]
fn unset_or_empty_names_the_executable() {
    for invoked_as in [None, Some("")] {
        let (stdout, _, _) = run(&["--help"], invoked_as);
        assert!(
            stdout.contains("Usage: winter-workspace"),
            "{invoked_as:?}: {stdout}"
        );

        let (_, stderr, _) = run(&["context", "nowhere"], invoked_as);
        assert!(
            stderr.contains("`winter-workspace context topics`"),
            "{invoked_as:?}: {stderr}"
        );
    }
}

#[test]
fn the_version_line_names_the_executable_however_invoked() {
    let (stdout, _, _) = run(&["--version"], Some("winter workspace"));

    assert_eq!(
        stdout,
        concat!("winter-workspace ", env!("CARGO_PKG_VERSION"), "\n")
    );
}

#[test]
fn init_commits_the_launcher_form_however_invoked_and_its_remedy_names_the_invoked_program() {
    let tree = TempTree::new().expect("an isolated tree");

    let (stdout, _, exit) = run_in(&tree, &["init"], Some("other workspace"));

    assert_eq!(exit, Exit::Code(0));
    assert!(stdout.contains("`other workspace setup`"), "{stdout}");
    let agents = fs::read_to_string(tree.workspace_dir().join("AGENTS.md")).expect("AGENTS.md");
    assert!(
        agents.contains("<!-- >>> winter-workspace/safety"),
        "{agents}"
    );
    assert!(
        agents.contains("`winter workspace env create <env>`"),
        "{agents}"
    );
    assert!(
        !agents.contains("other workspace") && !agents.contains("winter-workspace "),
        "{agents}"
    );

    let (_, stderr, exit) = run_in(&tree, &["init"], Some("other workspace"));

    assert_eq!(exit, Exit::Code(1));
    assert!(
        stderr.contains("run `other workspace setup` to reconcile it"),
        "{stderr}"
    );
}

#[test]
fn no_child_process_inherits_the_invoked_name() {
    let tree = TempTree::new().expect("an isolated tree");
    let seed = CommitSpec {
        message: "seed".into(),
        files: vec![("README".into(), b"fixture\n".to_vec())],
        ..CommitSpec::default()
    };
    WorkspaceBuilder::new(&tree)
        .config(
            r#"
prefix = "child"
[[project_repository]]
name = "api"
url = "https://fixture.invalid/api.git"
"#,
        )
        .remote("api", vec![seed])
        .root_repository("")
        .build()
        .expect("a workspace and its seeded remote");
    let calls = tree.root().join("calls");
    fs::create_dir_all(&calls).expect("the calls directory");
    tree.executable(
        &tree.root().join("bin/git"),
        &format!(
            "#!/bin/sh\nPATH=${{PATH#*:}}\nexport PATH\nenv > '{calls}/git-env.'$$\nexec git \"$@\"\n",
            calls = calls.display(),
        ),
    )
    .expect("a git stand-in that records its environment");

    let (stdout, stderr, exit) = run_in(&tree, &["setup"], Some("other workspace"));

    assert_eq!(exit, Exit::Code(0), "{stdout}{stderr}");
    let records: Vec<String> = fs::read_dir(&calls)
        .expect("the calls directory")
        .map(|entry| fs::read_to_string(entry.expect("an entry").path()).expect("a record"))
        .collect();
    assert!(!records.is_empty(), "setup starts git");
    for record in records {
        assert!(record.contains("PATH="), "{record}");
        assert!(!record.contains("WINTER_INVOKED_AS"), "{record}");
    }
}
