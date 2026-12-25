//! `prune` through the built binary: the confirmation is answered from the process's stdin.

use std::path::Path;

use winter_workspace_test_support::{
    CommitSpec, Exit, Observation, TempTree, WorkspaceBuilder, invoke,
};

/// A workspace that declares no repositories but holds clean clones under `projects/`.
fn fixture(names: &[&str]) -> TempTree {
    let tree = TempTree::new().expect("an isolated tree");
    let seed = CommitSpec {
        message: "seed".into(),
        files: vec![("README".into(), b"fixture\n".to_vec())],
        ..CommitSpec::default()
    };
    let mut builder = WorkspaceBuilder::new(&tree).config("");
    for &name in names {
        builder = builder.remote(name, vec![seed.clone()]).project(name);
    }
    builder.build().expect("a workspace");
    tree
}

fn prune(tree: &TempTree, args: &[&str], stdin: &[u8]) -> Observation {
    let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
    invocation.args = args.iter().copied().map(Into::into).collect();
    invocation.stdin = stdin.to_vec();
    invoke(invocation).expect("an observation")
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("UTF-8")
}

#[test]
fn a_yes_on_a_piped_stdin_removes_a_safe_orphan() {
    let tree = fixture(&["old"]);
    let orphan = tree.workspace_dir().join("projects/old");

    let observed = prune(&tree, &["prune"], b"y\n");

    assert_eq!(observed.exit, Exit::Code(0), "{observed:?}");
    assert_eq!(text(&observed.stderr), "", "{observed:?}");
    assert_eq!(
        text(&observed.stdout),
        format!(
            "  {:<18} {}   [projects/]\nRemove 1 orphan(s)? [y/N]:   remove projects/old\n",
            "project_clone",
            orphan.display()
        )
    );
    assert!(!orphan.exists());
}

#[test]
fn yes_with_closed_stdin_skips_the_prompt_and_removes_only_the_safe_orphan() {
    let tree = fixture(&["old", "busy"]);
    let projects = tree.workspace_dir().join("projects");
    let dirty = projects.join("busy/README");
    std::fs::write(&dirty, "local work\n").expect("dirty the clone");

    let observed = prune(&tree, &["prune", "--yes"], b"");

    assert_eq!(observed.exit, Exit::Code(0), "{observed:?}");
    assert_eq!(text(&observed.stderr), "", "{observed:?}");
    let stdout = text(&observed.stdout);
    assert!(!stdout.contains("[y/N]"), "{stdout}");
    assert!(stdout.contains("  remove projects/old\n"), "{stdout}");
    assert!(
        stdout.contains("  skip   projects/busy (uncommitted or untracked changes)\n"),
        "{stdout}"
    );
    assert!(!projects.join("old").exists());
    assert_eq!(
        std::fs::read_to_string(dirty).expect("local work"),
        "local work\n"
    );
}

#[test]
fn an_empty_stdin_exits_1_and_names_yes_and_removes_nothing() {
    let tree = fixture(&["old"]);
    let orphan = tree.workspace_dir().join("projects/old");

    let observed = prune(&tree, &["prune"], b"");

    assert_eq!(observed.exit, Exit::Code(1), "{observed:?}");
    assert_eq!(
        text(&observed.stderr),
        "error: stdin closed before confirmation\ntip: re-run with --yes to confirm\n",
        "{observed:?}"
    );
    assert!(
        text(&observed.stdout).ends_with("Remove 1 orphan(s)? [y/N]: "),
        "{observed:?}"
    );
    assert!(orphan.join("README").is_file());
}
