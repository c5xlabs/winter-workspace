//! The name the program goes by in what it prints. Guidance and messages that tell the reader to run a command
//! write [`PROGRAM`] where the program's name goes; the token is replaced on the way out with the name the program
//! was invoked as, so a copied command runs as typed.
//!
//! Pure: [`render`] is a function of its inputs, and [`Naming`] only rewrites the bytes it is handed.

use std::borrow::Cow;
use std::io::{self, Write};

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

/// A writer that replaces [`PROGRAM`] with a name in the bytes it passes on, also when the token is split across
/// writes: a tail that may begin the token is held until the next write, a flush, or the drop.
pub struct Naming<'n, W: Write> {
    inner: W,
    name: &'n [u8],
    held: Vec<u8>,
}

impl<'n, W: Write> Naming<'n, W> {
    pub fn new(inner: W, name: &'n str) -> Self {
        Self {
            inner,
            name: name.as_bytes(),
            held: Vec::new(),
        }
    }

    /// Passes `bytes` on, held tail first, keeping back only a tail that is a proper prefix of the token.
    fn pass(&mut self, bytes: &[u8], at_end: bool) -> io::Result<()> {
        let mut pending = std::mem::take(&mut self.held);
        pending.extend_from_slice(bytes);
        let token = PROGRAM.as_bytes();
        let mut out = Vec::with_capacity(pending.len());
        let mut at = 0;
        while at < pending.len() {
            let rest = &pending[at..];
            if rest.starts_with(token) {
                out.extend_from_slice(self.name);
                at += token.len();
            } else if !at_end && token.starts_with(rest) {
                self.held = rest.to_vec();
                break;
            } else {
                out.push(pending[at]);
                at += 1;
            }
        }
        self.inner.write_all(&out)
    }
}

impl<W: Write> Write for Naming<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pass(bytes, false)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.pass(&[], true)?;
        self.inner.flush()
    }
}

impl<W: Write> Drop for Naming<'_, W> {
    fn drop(&mut self) {
        // What the stream refuses here is lost, as any write after the ending is.
        let _ = self.pass(&[], true);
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

    fn written(chunks: &[&[u8]], name: &str) -> String {
        let mut sink = Vec::new();
        {
            let mut naming = Naming::new(&mut sink, name);
            for chunk in chunks {
                naming.write_all(chunk).unwrap();
            }
        }
        String::from_utf8(sink).unwrap()
    }

    #[test]
    fn the_writer_replaces_a_token_split_across_writes() {
        assert_eq!(
            written(&[b"run `%pro", b"gram% setup`\n"], "w w"),
            "run `w w setup`\n"
        );
        assert_eq!(written(&[b"a %", b"", b"program%"], "x"), "a x");
    }

    #[test]
    fn the_writer_releases_a_held_tail_that_never_completes() {
        assert_eq!(written(&[b"50%", b" done"], "x"), "50% done");
        assert_eq!(written(&[b"ends in %prog"], "x"), "ends in %prog");
        assert_eq!(written(&[b"%%program%"], "x"), "%x");
    }

    #[test]
    fn a_flush_writes_the_held_tail() {
        let mut sink = Vec::new();
        let mut naming = Naming::new(&mut sink, "x");
        naming.write_all(b"prompt %").unwrap();
        naming.flush().unwrap();
        drop(naming);
        assert_eq!(sink, b"prompt %");
    }
}
