//! The name the program goes by in what it prints. Guidance and messages that tell the reader to run a command
//! write [`PROGRAM`] where the program's name goes, and whatever renders that text for the reader replaces the token
//! with the name the program was invoked as, so a copied command runs as typed. Only Winter's own text is rendered:
//! data the program passes through — exported values, diffs, a child's output, configuration — is written as it is.
//!
//! Pure: [`render`] is a function of its inputs.

use std::borrow::Cow;

/// The token that stands for the program's name in guidance and messages.
pub const PROGRAM: &str = "%program%";

/// The name the program goes by when nothing says how it was invoked: its executable's name.
pub const EXECUTABLE: &str = "winter-workspace";

/// The name committed files use, whatever the invocation: the launcher's form, which every install provides.
pub const COMMITTED: &str = "winter workspace";

/// The name the program was invoked as: `invoked_as` when it is non-empty, else [`EXECUTABLE`].
pub fn invoked_name(invoked_as: Option<&str>) -> &str {
    invoked_as
        .filter(|name| !name.is_empty())
        .unwrap_or(EXECUTABLE)
}

/// `text` with every [`PROGRAM`] replaced by `name`.
pub fn render<'t>(text: &'t str, name: &str) -> Cow<'t, str> {
    if text.contains(PROGRAM) {
        Cow::Owned(text.replace(PROGRAM, name))
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_invoked_name_is_the_given_value_or_the_executable_name() {
        assert_eq!(invoked_name(Some("winter workspace")), "winter workspace");
        assert_eq!(invoked_name(Some("other workspace")), "other workspace");
        assert_eq!(invoked_name(Some("")), "winter-workspace");
        assert_eq!(invoked_name(None), "winter-workspace");
    }

    #[test]
    fn render_replaces_every_token_and_borrows_text_without_one() {
        assert_eq!(
            render(
                "run `%program% setup`, then `%program% env create a`",
                "winter workspace"
            ),
            "run `winter workspace setup`, then `winter workspace env create a`"
        );
        assert!(matches!(render("no token %prog", "x"), Cow::Borrowed(_)));
    }
}
