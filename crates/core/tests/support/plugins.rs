//! The plugin fixture the plugin commands' tests share: a workspace with environment `alpha` holding worktrees of
//! `api` and `web`, a standalone `lib`, a launch home under the tree, and plugins written as `/bin/sh` scripts that
//! record what they read in their own directory. A test file declares `in_process` beside it.

#![allow(dead_code, reason = "each test file uses part of the fixture")]

use std::fs;
use std::path::{Path, PathBuf};

use winter_workspace_test_support::{CommitSpec, Git, TempTree, WorkspaceBuilder};

use super::in_process::{Ended, InProcess};

const CONFIG: &str = "main_branch = \"main\"\nenv_aliases = [\"alpha\"]\n\
    base_port = 5000\nports_per_env = 10\n\n\
    [[project_repository]]\nname = \"api\"\n\n[[project_repository]]\nname = \"web\"\n\n\
    [[standalone_repository]]\nname = \"lib\"\n";

pub struct Fixture {
    pub tree: TempTree,
    pub root: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let tree = TempTree::new().expect("an isolated tree");
        let root = WorkspaceBuilder::new(&tree)
            .config(CONFIG)
            .seeded_project("api", &["alpha"])
            .seeded_project("web", &["alpha"])
            .remote(
                "lib",
                vec![CommitSpec {
                    message: "seed".to_owned(),
                    files: vec![("README".to_owned(), b"x\n".to_vec())],
                    ..CommitSpec::default()
                }],
            )
            .build()
            .expect("a workspace")
            .root;
        Git::new(&tree)
            .expect("git")
            .clone_remote("lib", &root.join("lib"))
            .expect("a clone");
        Self { tree, root }
    }

    pub fn home(&self) -> PathBuf {
        self.tree.root().join("home")
    }

    /// The directory of the personal plugin `id`.
    pub fn personal(&self, id: &str) -> PathBuf {
        self.home().join(".config/winter/plugins").join(id)
    }

    /// Writes `declaration` as the `winter-plugin.toml` of `directory`.
    pub fn declare(&self, directory: &Path, declaration: &str) {
        fs::create_dir_all(directory).expect("a plugin directory");
        fs::write(directory.join("winter-plugin.toml"), declaration).expect("a declaration");
    }

    /// Writes the program `name` of `directory`: a script that copies its request to `<name>.request` and replies
    /// `reply`.
    pub fn program(&self, directory: &Path, name: &str, reply: &str) {
        self.tree
            .executable(
                &directory.join(name),
                &format!("#!/bin/sh\ncat > {name}.request\nprintf '%s' '{reply}'\n"),
            )
            .expect("a program");
    }

    /// What the program `name` of `directory` read, or `None` when it never ran.
    pub fn received(&self, directory: &Path, name: &str) -> Option<Vec<u8>> {
        fs::read(directory.join(format!("{name}.request"))).ok()
    }

    /// An invocation of `args` in the workspace under the tree's pinned environment and launch home.
    pub fn run(&self, args: &[&str]) -> Ended {
        InProcess::new(args)
            .cwd(&self.root)
            .pinned(&self.tree.env())
            .homes(Some(&self.home()), |_| None)
            .run()
    }

    /// The same invocation, with an interrupt already noted, as if one had arrived as the program started.
    pub fn run_interrupted(&self, args: &[&str]) -> Ended {
        InProcess::new(args)
            .cwd(&self.root)
            .pinned(&self.tree.env())
            .homes(Some(&self.home()), |_| None)
            .interrupt_pending()
            .run()
    }

    /// Writes the program `name` of `directory`: a script that reads its request and then sleeps far past any
    /// test's patience, so only a cancellation ends it promptly.
    pub fn slow_program(&self, directory: &Path, name: &str) {
        self.tree
            .executable(
                &directory.join(name),
                &format!("#!/bin/sh\ncat > {name}.request\nexec sleep 60\n"),
            )
            .expect("a program");
    }
}

/// The refusal a run ended with, which wrote nothing.
#[track_caller]
pub fn refusal(ended: Ended) -> String {
    assert_eq!(ended.stdout, "", "stdout");
    match ended.termination {
        winter_workspace_core::Termination::Command(error) => error.to_string(),
        other => panic!("not a refusal: {other:?}"),
    }
}
