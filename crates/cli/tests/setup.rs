//! Overlapping executable reconciliation, with real Git and locked workspace persistence.

use std::fs;
use std::path::Path;
use std::thread;

use winter_workspace_core::{OsFiles, allocate_index, read_lock};
use winter_workspace_test_support::{
    CommitSpec, Exit, Git, Invocation, Observation, TempTree, WorkspaceBuilder, invoke,
};

fn invocation(tree: &TempTree, participant: &str) -> Invocation {
    let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
    invocation.args = ["setup"].map(Into::into).into();
    invocation.env.set("WINTER_TEST_PARTICIPANT", participant);
    invocation
}

fn success(observed: &Observation) {
    assert_eq!(observed.exit, Exit::Code(0), "{observed:?}");
    assert!(observed.stderr.is_empty(), "{observed:?}");
}

/// A run that may have waited for an overlapping one: it succeeds, and its stderr is empty or the one notice
/// that it waited for the setup of `tree`'s workspace.
fn success_after_any_wait(tree: &TempTree, observed: &Observation) {
    assert_eq!(observed.exit, Exit::Code(0), "{observed:?}");
    assert!(
        observed.stderr.is_empty() || observed.stderr == waited(tree).as_bytes(),
        "{observed:?}"
    );
}

/// A run that waited for the lock: it succeeds, and its stderr is the one notice.
fn success_after_a_wait(tree: &TempTree, observed: &Observation) {
    assert_eq!(observed.exit, Exit::Code(0), "{observed:?}");
    assert_eq!(observed.stderr, waited(tree).as_bytes(), "{observed:?}");
}

/// The notice a run gives once when it waits for the setup of `tree`'s workspace.
fn waited(tree: &TempTree) -> String {
    format!(
        "waiting for another setup of {} to finish\n",
        tree.workspace_dir().display()
    )
}

/// Takes the setup lock of `tree`'s workspace as another holder would.
fn hold_setup_lock(tree: &TempTree) -> fs::File {
    let holder = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(tree.workspace_dir().join(".winter/setup.lock"))
        .expect("lock file");
    holder.lock().expect("held lock");
    holder
}

/// Returns once `count` requests wait on the setup lock of `tree`'s workspace, read from the kernel's table of
/// locks, so a test knows the runs it started are blocked on the lock rather than guessing from time.
#[cfg(target_os = "linux")]
fn await_waiters(tree: &TempTree, count: usize) {
    use std::os::unix::fs::MetadataExt;
    let inode = fs::metadata(tree.workspace_dir().join(".winter/setup.lock"))
        .expect("lock file")
        .ino();
    let suffix = format!(":{inode}");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let table = fs::read_to_string("/proc/locks").expect("lock table");
        let blocked = table
            .lines()
            .filter(|line| {
                let mut fields = line.split_whitespace();
                fields.nth(1) == Some("->")
                    && line
                        .split_whitespace()
                        .any(|field| field.ends_with(&suffix))
            })
            .count();
        if blocked >= count {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{blocked} of {count} runs wait on the lock"
        );
        thread::yield_now();
    }
}

fn unique_state(tree: &TempTree) {
    let exclude = fs::read_to_string(tree.workspace_dir().join(".git/info/exclude"))
        .expect("workspace exclude");
    for name in [
        "winter-dir/projects",
        "winter-workspace/artifacts",
        "winter-workspace/workspace-skills",
        "winter-config",
        "tools",
    ] {
        for marker in [
            format!("# >>> {name} (managed by winter)"),
            format!("# <<< {name}"),
        ] {
            assert_eq!(
                exclude.lines().filter(|line| *line == marker).count(),
                1,
                "{marker}: {exclude}"
            );
        }
    }
    for entry in ["/projects/", "/tools/", ".claude/skills/concurrent-*"] {
        assert_eq!(
            exclude.lines().filter(|line| *line == entry).count(),
            1,
            "{entry}: {exclude}"
        );
    }
    let root = tree.workspace_dir();
    let lock = fs::read_to_string(root.join(".winter/config.lock")).expect("pinned lock");
    // The reader merges duplicate names, so check raw records as well as their interpreted values.
    assert_eq!(lock.matches("[[standalone]]").count(), 1, "{lock}");
    let entries = read_lock(&OsFiles, &root).expect("valid lock");
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries["tools"].r#ref, "v1");
    let git = Git::new(tree).expect("git");
    for (remote, location) in [("api", "projects/api"), ("tools", "tools")] {
        let expected = git
            .run(
                &tree.root().join(format!("remotes/{remote}.git")),
                &["rev-parse", "HEAD"],
            )
            .expect("seed HEAD");
        let actual = git
            .run(&root.join(location), &["rev-parse", "HEAD"])
            .expect("clone HEAD");
        assert_eq!(actual, expected, "{location}");
        if remote == "tools" {
            assert_eq!(entries["tools"].commit.as_str(), actual.trim());
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn overlapping_initializations_both_succeed_with_unique_state_and_recover_on_rerun() {
    let tree = TempTree::new().expect("isolated tree");
    let seed = CommitSpec {
        message: "seed".into(),
        files: vec![("README".into(), b"fixture\n".to_vec())],
        tag: Some("v1".into()),
        ..CommitSpec::default()
    };
    WorkspaceBuilder::new(&tree)
        .config(
            r#"
prefix = "concurrent"
[[project_repository]]
name = "api"
url = "https://fixture.invalid/api.git"
[[standalone_repository]]
name = "tools"
url = "https://fixture.invalid/tools.git"
ref = "v1"
"#,
        )
        .remote("api", vec![seed.clone()])
        .remote("tools", vec![seed])
        .root_repository("")
        .build()
        .expect("workspace and seeded remotes");

    // The test holds the lock until both runs wait on it, so the two are known to overlap; once released, they
    // take turns and both succeed.
    fs::create_dir_all(tree.workspace_dir().join(".winter")).expect("workspace directory");
    let holder = hold_setup_lock(&tree);
    let (first, second) = thread::scope(|scope| {
        let first = scope.spawn(|| invoke(invocation(&tree, "first")));
        let second = scope.spawn(|| invoke(invocation(&tree, "second")));
        await_waiters(&tree, 2);
        drop(holder);
        (first.join(), second.join())
    });
    let first = first
        .expect("first worker")
        .expect("first bounded invocation");
    let second = second
        .expect("second worker")
        .expect("second bounded invocation");
    success_after_a_wait(&tree, &first);
    success_after_a_wait(&tree, &second);
    unique_state(&tree);

    let third = invoke(invocation(&tree, "rerun")).expect("bounded recovery invocation");
    success(&third);
    assert!(
        !String::from_utf8_lossy(&third.stdout).contains("cloned to"),
        "{third:?}"
    );
    unique_state(&tree);
}

#[test]
fn two_environments_initialized_at_once_record_different_indexes() {
    let tree = TempTree::new().expect("isolated tree");
    // Nothing here writes the source's shared git configuration, so the two runs contend on the allocation.
    // No aliases and a band of two slots, in which both names start at the same one: whichever allocates second
    // has to see the entry of the first.
    let wanted = |name: &str| allocate_index(name, &[], 4, &[]).expect("a free band");
    assert_eq!(wanted("alpha"), wanted("beta"), "one slot, wanted by both");
    WorkspaceBuilder::new(&tree)
        .config(
            r#"
env_aliases = []
envs_per_workspace = 4
[[project_repository]]
name = "api"
url = "https://fixture.invalid/api.git"
"#,
        )
        .remote(
            "api",
            vec![CommitSpec {
                message: "seed".into(),
                files: vec![("README".into(), b"fixture\n".to_vec())],
                ..CommitSpec::default()
            }],
        )
        .project("api")
        .root_repository("")
        .build()
        .expect("workspace and seeded remote");
    let environment = |name: &str| {
        let mut invocation = invocation(&tree, name);
        invocation.args = ["env", "create", name].map(Into::into).into();
        invocation
    };

    let (alpha, beta) = thread::scope(|scope| {
        let alpha = scope.spawn(|| invoke(environment("alpha")));
        let beta = scope.spawn(|| invoke(environment("beta")));
        (alpha.join(), beta.join())
    });

    success(&alpha.expect("alpha worker").expect("alpha invocation"));
    success(&beta.expect("beta worker").expect("beta invocation"));
    let state = fs::read_to_string(tree.workspace_dir().join(".winter/state.toml"))
        .expect("the state file");
    let index = |name: &str| {
        let prefix = format!("{name} = ");
        state
            .lines()
            .find_map(|line| line.strip_prefix(&prefix))
            .unwrap_or_else(|| panic!("no index for {name}: {state}"))
    };
    assert_ne!(index("alpha"), index("beta"), "{state}");
    let exclude = fs::read_to_string(tree.workspace_dir().join(".git/info/exclude"))
        .expect("workspace exclude");
    for name in ["alpha", "beta"] {
        for line in [
            format!("# >>> winter-dir/{name} (managed by winter)"),
            format!("/{name}/"),
            format!("# <<< winter-dir/{name}"),
        ] {
            assert_eq!(
                exclude.lines().filter(|found| *found == line).count(),
                1,
                "{line}: {exclude}"
            );
        }
        assert!(tree.workspace_dir().join(name).join("api/README").is_file());
    }
}

#[test]
fn a_space_kind_under_the_home_directory_of_the_process_gives_the_rule_of_that_directory() {
    let tree = TempTree::new().expect("isolated tree");
    WorkspaceBuilder::new(&tree)
        .config(
            "[space.kinds]\nart = '~/art'\n\
             [[standalone_repository]]\nname = 'kit'\nurl = 'https://fixture.invalid/kit.git'\n",
        )
        .remote(
            "kit",
            vec![CommitSpec {
                message: "seed".into(),
                files: vec![(
                    "winter-ext.toml".into(),
                    b"prefix = \"kit\"\n[excludes]\nspace_kinds = [\"art\"]\n".to_vec(),
                )],
                ..CommitSpec::default()
            }],
        )
        .root_repository("")
        .build()
        .expect("workspace and seeded remote");
    let home = tree.workspace_dir().join("home");
    let mut invocation = invocation(&tree, "home");
    invocation
        .env
        .set("HOME", home.to_str().expect("a UTF-8 path"));

    success(&invoke(invocation).expect("invocation"));

    let exclude = fs::read_to_string(tree.workspace_dir().join(".git/info/exclude"))
        .expect("workspace exclude");
    assert!(
        exclude.contains(".opencode/agent/kit-*\n/home/art/\n# <<< kit\n"),
        "{exclude}"
    );
    assert!(!home.exists());
}

#[test]
fn the_workspace_hook_reads_the_binary_stdin_and_sees_no_git_prompt_the_invocation_lacks() {
    let tree = TempTree::new().expect("isolated tree");
    WorkspaceBuilder::new(&tree)
        .config("[[standalone_repository]]\nname = 'kit'\n")
        .root_repository("")
        .build()
        .expect("workspace");
    let source = tree.workspace_dir().join("kit");
    let git = Git::new(&tree).expect("git");
    git.init(&source, "main").expect("extension repository");
    git.commit(
        &source,
        &CommitSpec {
            message: "seed".into(),
            files: vec![(
                "winter-ext.toml".into(),
                b"[hooks]\non_workspace_reconcile = 'hook'\n".to_vec(),
            )],
            ..CommitSpec::default()
        },
    )
    .expect("manifest");
    let log = tree.root().join("hook.log");
    tree.executable(
        &source.join("hook"),
        &format!(
            "#!/bin/sh\nread line\nprintf '%s|%s\\n' \"$line\" \"${{GIT_TERMINAL_PROMPT-unset}}\" >>'{}'\n",
            log.display()
        ),
    )
    .expect("executable hook");
    let mut invocation = tree.invocation(Path::new(env!("CARGO_BIN_EXE_winter-workspace")));
    invocation.args = ["setup"].map(Into::into).into();
    invocation.stdin = b"answer\n".to_vec();
    invocation.env.remove("GIT_TERMINAL_PROMPT");

    let observed = invoke(invocation).expect("bounded invocation");

    success(&observed);
    assert_eq!(
        fs::read_to_string(&log).expect("hook log"),
        "answer|unset\n"
    );
}

/// The three copies of the agent `rev` of `kit` whose body is `line` 2048 times, by their paths in the workspace.
fn rev_copies(line: &str) -> [(&'static str, String); 3] {
    let body = line.repeat(2048);
    [
        (
            ".claude/agents/kit-rev.md",
            format!("---\nname: rev\ndescription: rev\nmodel: sonnet\n---\n\n{body}"),
        ),
        (
            ".codex/agents/kit-rev.toml",
            format!(
                "name = \"rev\"\ndescription = \"rev\"\nmodel = \"gpt-6.1-terra\"\ndeveloper_instructions = \"\"\"\n{body}\"\"\"\n"
            ),
        ),
        (
            ".opencode/agent/kit-rev.md",
            format!(
                "---\ndescription: rev\nmodel: anthropic/claude-sonnet-5-5\nmode: subagent\n---\n\n{body}"
            ),
        ),
    ]
}

#[test]
fn overlapping_initializations_never_show_a_reader_part_of_an_agent_copy() {
    let tree = TempTree::new().expect("isolated tree");
    WorkspaceBuilder::new(&tree)
        .config("[[standalone_repository]]\nname = 'kit'\n")
        .root_repository("")
        .build()
        .expect("workspace");
    let root = tree.workspace_dir();
    let source = root.join("kit");
    let git = Git::new(&tree).expect("git");
    git.init(&source, "main").expect("extension repository");
    git.commit(
        &source,
        &CommitSpec {
            message: "seed".into(),
            files: vec![("winter-ext.toml".into(), b"prefix = \"kit\"\n".to_vec())],
            ..CommitSpec::default()
        },
    )
    .expect("manifest");
    fs::create_dir(source.join("agents")).expect("agent directory");

    // A participant leaves a mark at its first call of git, so a mark is that of a run under way, and the
    // worker that started the run has not finished before the run has ended. A pass of reads between the two
    // is one taken while that run was under way; a pass before the mark or after the worker tells nothing.
    let marks = tree.root().join("calls");
    tree.executable(
        &tree.root().join("bin/git"),
        &format!(
            "#!/bin/sh\nPATH=${{PATH#*:}}\nexport PATH\n: > '{}'/\"$WINTER_TEST_PARTICIPANT\"\nexec git \"$@\"\n",
            marks.display()
        ),
    )
    .expect("marking git");

    let lines = ["the first body\n", "the second body\n"];
    let mut earlier: Option<[(&str, String); 3]> = None;
    for round in 0..6 {
        for participant in ["first", "second"] {
            match fs::remove_file(marks.join(participant)) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    panic!("round {round}: the mark of {participant}: {error}")
                }
                _ => {}
            }
        }
        let line = lines[round % 2];
        fs::write(
            source.join("agents/rev.md"),
            format!("---\ndescription: rev\n---\n{}", line.repeat(2048)),
        )
        .expect("canonical agent");
        let current = rev_copies(line);

        let (first, second) = thread::scope(|scope| {
            let first = scope.spawn(|| invoke(invocation(&tree, "first")));
            let second = scope.spawn(|| invoke(invocation(&tree, "second")));
            let mut done = false;
            let mut during = 0_usize;
            // One more pass after both have ended reads what they left.
            while !done {
                done = first.is_finished() && second.is_finished();
                let under_way = [marks.join("first").exists(), marks.join("second").exists()];
                for (index, (copy, expected)) in current.iter().enumerate() {
                    match fs::read(root.join(copy)) {
                        Ok(found) => {
                            let whole = found == expected.as_bytes()
                                || earlier
                                    .as_ref()
                                    .is_some_and(|earlier| found == earlier[index].1.as_bytes());
                            assert!(
                                whole,
                                "round {round}: {copy} holds {} bytes that are neither copy",
                                found.len()
                            );
                        }
                        Err(error) => assert!(
                            earlier.is_none() && error.kind() == std::io::ErrorKind::NotFound,
                            "round {round}: {copy}: {error}"
                        ),
                    }
                }
                let still = [!first.is_finished(), !second.is_finished()];
                if (under_way[0] && still[0]) || (under_way[1] && still[1]) {
                    during += 1;
                }
            }
            assert!(
                during > 0,
                "round {round}: no pass of reads was taken while a run was under way"
            );
            (first.join(), second.join())
        });
        success_after_any_wait(
            &tree,
            &first
                .expect("first worker")
                .expect("first bounded invocation"),
        );
        success_after_any_wait(
            &tree,
            &second
                .expect("second worker")
                .expect("second bounded invocation"),
        );
        earlier = Some(current);
    }

    success(&invoke(invocation(&tree, "rerun")).expect("bounded third invocation"));
    for (copy, expected) in rev_copies("the second body\n") {
        assert_eq!(
            fs::read_to_string(root.join(copy)).expect("a copy"),
            expected,
            "{copy}"
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_setup_waits_once_for_the_holder_of_the_workspace_lock_and_not_for_one_that_has_ended() {
    let tree = TempTree::new().expect("isolated tree");
    WorkspaceBuilder::new(&tree)
        .config("")
        .root_repository("")
        .build()
        .expect("workspace");
    let root = tree.workspace_dir();

    let holder = hold_setup_lock(&tree);
    let observed = thread::scope(|scope| {
        let mut json = invocation(&tree, "waiter");
        json.args = ["setup", "--json"].map(Into::into).into();
        let waiter = scope.spawn(|| invoke(json));
        await_waiters(&tree, 1);
        drop(holder);
        waiter.join()
    });
    let observed = observed.expect("waiter worker").expect("waiter invocation");
    success_after_a_wait(&tree, &observed);
    let stdout = String::from_utf8(observed.stdout).expect("UTF-8 stdout");
    assert!(!stdout.is_empty());
    for line in stdout.lines() {
        serde_json::from_str::<serde_json::Value>(line).expect("one JSON event per line");
    }

    // A holder that has ended holds nothing: the file stays and the next run does not wait.
    assert!(root.join(".winter/setup.lock").is_file());
    success(&invoke(invocation(&tree, "after")).expect("bounded invocation"));
    let status = Git::new(&tree)
        .expect("git")
        .run(&root, &["status", "--porcelain", "--", ".winter"])
        .expect("status");
    assert_eq!(status, "", "the lock is not in the root's status");
}

#[test]
fn a_nested_workspace_does_not_wait_for_the_setup_lock_of_its_parent() {
    let tree = TempTree::new().expect("isolated tree");
    WorkspaceBuilder::new(&tree)
        .config("")
        .root_repository("")
        .build()
        .expect("workspace");
    let nested = tree.workspace_dir().join("alpha");
    fs::create_dir_all(nested.join(".winter")).expect("nested workspace");
    fs::write(nested.join(".winter/config.toml"), "").expect("nested configuration");

    let _parent = hold_setup_lock(&tree);
    let mut call = invocation(&tree, "nested");
    call.cwd = nested.clone();
    success(&invoke(call).expect("bounded invocation"));
    assert!(nested.join(".winter/setup.lock").is_file());
}
