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

    /// An invocation of `args` as [`Fixture::run`] makes, in which an interrupt is noted once the program `name` of
    /// `directory`, written by [`Fixture::stoppable_program`], has started. Returns what the invocation ended with, and
    /// whether the command deferred the interrupt when it was noted, or `None` when the program never started.
    pub fn run_interrupted_once_started(
        &self,
        args: &[&str],
        directory: &Path,
        name: &str,
    ) -> (Ended, Option<bool>) {
        let ready = directory.join(format!("{name}.ready"));
        let _contained = Contained(ready.clone());
        InProcess::new(args)
            .cwd(&self.root)
            .pinned(&self.tree.env())
            .homes(Some(&self.home()), |_| None)
            .run_interrupting(|| ready.exists())
    }

    /// Writes the program `name` of `directory`: a script that copies its request to `<name>.request`, writes the
    /// number of its process group to `<name>.ready`, and waits on a bounded sleep; a SIGTERM makes it write
    /// `<name>.stopped` and exit.
    pub fn stoppable_program(&self, directory: &Path, name: &str) {
        self.tree
            .executable(
                &directory.join(name),
                &format!(
                    "#!/bin/sh
cat > {name}.request
                     trap 'echo > {name}.stopped; exit 143' TERM
                     sleep 30 &
                     echo $$ > {name}.ready.tmp && mv {name}.ready.tmp {name}.ready
                     wait
"
                ),
            )
            .expect("a program");
    }

    /// Whether the program `name` of `directory` wrote that a SIGTERM stopped it.
    pub fn stopped(&self, directory: &Path, name: &str) -> bool {
        directory.join(format!("{name}.stopped")).exists()
    }
}

/// Kills the process group a [`Fixture::stoppable_program`] recorded in the ready file at `.0`, if any, when
/// dropped, so the stand-in never outlives its test.
struct Contained(PathBuf);

impl Drop for Contained {
    fn drop(&mut self) {
        if let Ok(group) = fs::read_to_string(&self.0) {
            let _ = std::process::Command::new("kill")
                .args(["-KILL", "--", &format!("-{}", group.trim())])
                .stderr(std::process::Stdio::null())
                .status();
        }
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
