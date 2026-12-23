//! The program port over an isolated tree, for the component tests that call a library entry directly.

use winter_workspace_core::{OsPrograms, ProcessEnv};
use winter_workspace_test_support::TempTree;

/// The program port that starts programs under the pinned environment of `tree`, with the stand-in
/// `bin/winter-workspace` of `tree` as the running executable.
pub fn pinned(tree: &TempTree) -> OsPrograms {
    let env = ProcessEnv::from_vars(
        tree.env()
            .variables()
            .map(|(name, value)| (name.to_owned(), value.to_owned())),
    );
    OsPrograms::new(&env, false).with_workspace(tree.root().join("bin/winter-workspace"))
}
