//! The eager safety block of the workspace's `AGENTS.md`, which also holds the import of `AGENTS.winter.md`.
//!
//! The file is shared with the user: nothing outside the block is rewritten, and a conflict writes nothing.
//! Each entry is one update of the file through the file port.

use std::io;
use std::path::{Path, PathBuf};

use crate::files::WriteFiles;
use crate::managed_block::{Markers, Position, Shape, replace_or_insert, shape, strip};
use crate::naming::{self, COMMITTED};
use crate::topics::eager_text;

/// The name of the managed block that holds the eager safety text.
pub const SAFETY_BLOCK: &str = "winter-workspace/safety";

const AGENTS_FILE: &str = "AGENTS.md";
/// The line that imports the extension context file, `AGENTS.winter.md`.
pub const CONTEXT_IMPORT: &str = "@AGENTS.winter.md";

/// What placing or refreshing the safety block did to `AGENTS.md`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    /// There was no file: it now holds the block alone.
    Created,
    /// The file was there, and the block was added to it or replaced.
    Updated,
    /// The file holds the current block already.
    Unchanged,
    /// There is no block to refresh.
    Absent,
    /// The file cannot take the block.
    Conflict(Conflict),
}

/// Why `AGENTS.md` is left as it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Conflict {
    /// A begin marker without its end, or more than one begin marker.
    MalformedBlock {
        path: PathBuf,
    },
    NotUtf8 {
        path: PathBuf,
    },
}

/// Whether an `AGENTS.md` without the block gets it.
#[derive(Clone, Copy)]
enum Missing {
    Place,
    Leave,
}

/// Puts the current safety block into `<root>/AGENTS.md`: a block that is there is replaced where it stands,
/// and otherwise it goes first in the file, which is created when there is none.
///
/// With `import`, the block ends with [`CONTEXT_IMPORT`], unless the file outside the block imports it already, as
/// [`imports_context`] decides.
pub fn place(writer: &dyn WriteFiles, root: &Path, import: bool) -> io::Result<Placement> {
    write_block(writer, root, Missing::Place, import)
}

/// Replaces the safety block `<root>/AGENTS.md` holds with the current one, `import` as for [`place`]. A file
/// without the block is left alone, whatever else it holds, and none is created.
pub fn refresh(writer: &dyn WriteFiles, root: &Path, import: bool) -> io::Result<Placement> {
    write_block(writer, root, Missing::Leave, import)
}

/// The spellings of a path that names `AGENTS.winter.md` beside `AGENTS.md`.
const CONTEXT_PATHS: [&str; 2] = ["AGENTS.winter.md", "./AGENTS.winter.md"];

/// Whether `content` imports `AGENTS.winter.md`: whether a line outside a fenced code block holds an
/// `@AGENTS.winter.md` or `@./AGENTS.winter.md` token outside an inline code span. A token begins a line or follows
/// whitespace, and ends the line or meets a character that cannot continue a path: whitespace, or punctuation other
/// than `.`, `-`, `_`, and `/`, or a `.` that ends the line or meets whitespace.
///
/// A fence opens on a line that begins, after indentation, with three or more backticks or tildes (a backtick fence's
/// info string holding no backtick) and closes on a later line holding only a run of the same character at least as
/// long; a fence left open runs to the end. A code span opens with a run of backticks and closes with the next run of
/// the same length on the line; an unmatched run is text.
pub(crate) fn imports_context(content: &str) -> bool {
    let mut fence: Option<(char, usize)> = None;
    for line in content.lines() {
        let trimmed = line.trim_start();
        match fence {
            Some((mark, length)) => {
                let run = leading_run(trimmed, mark);
                if run >= length && trimmed[run..].trim().is_empty() {
                    fence = None;
                }
            }
            None => {
                if let Some(opened) = fence_opening(trimmed) {
                    fence = Some(opened);
                } else if outside_code_spans(line)
                    .iter()
                    .any(|text| holds_token(text))
                {
                    return true;
                }
            }
        }
    }
    false
}

/// How many times `mark` repeats at the start of `text`.
fn leading_run(text: &str, mark: char) -> usize {
    text.chars().take_while(|c| *c == mark).count()
}

/// The character and length of the fence `trimmed` opens, if it opens one.
fn fence_opening(trimmed: &str) -> Option<(char, usize)> {
    ['`', '~'].into_iter().find_map(|mark| {
        let run = leading_run(trimmed, mark);
        let opens = run >= 3 && (mark == '~' || !trimmed[run..].contains('`'));
        opens.then_some((mark, run))
    })
}

/// The parts of `line` outside its inline code spans.
fn outside_code_spans(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut text_from = 0;
    let mut at = 0;
    while let Some(offset) = line[at..].find('`') {
        let open = at + offset;
        let length = leading_run(&line[open..], '`');
        let after = open + length;
        match closing_run(&line[after..], length) {
            Some(close) => {
                parts.push(&line[text_from..open]);
                at = after + close + length;
                text_from = at;
            }
            None => at = after,
        }
    }
    parts.push(&line[text_from..]);
    parts
}

/// Where in `text` the first run of exactly `length` backticks begins.
fn closing_run(text: &str, length: usize) -> Option<usize> {
    let mut at = 0;
    while let Some(offset) = text[at..].find('`') {
        let start = at + offset;
        let run = leading_run(&text[start..], '`');
        if run == length {
            return Some(start);
        }
        at = start + run;
    }
    None
}

/// Whether `text` holds an import token of `AGENTS.winter.md`.
fn holds_token(text: &str) -> bool {
    text.match_indices('@').any(|(at, _)| {
        let starts = text[..at]
            .chars()
            .next_back()
            .is_none_or(char::is_whitespace);
        let rest = &text[at + 1..];
        starts
            && CONTEXT_PATHS.iter().any(|path| {
                rest.strip_prefix(path).is_some_and(|after| {
                    let mut chars = after.chars();
                    match chars.next() {
                        None => true,
                        Some('.') => chars.next().is_none_or(char::is_whitespace),
                        Some(c) => {
                            c.is_whitespace()
                                || (!c.is_alphanumeric() && !matches!(c, '-' | '_' | '/'))
                        }
                    }
                })
            })
    })
}

fn write_block(
    writer: &dyn WriteFiles,
    root: &Path,
    missing: Missing,
    import: bool,
) -> io::Result<Placement> {
    let path = root.join(AGENTS_FILE);
    let mut placement = Placement::Absent;
    writer.update(&path, &mut |current| {
        let (decided, replacement) = decide(&path, current, missing, import);
        placement = decided;
        replacement
    })?;
    Ok(placement)
}

/// What becomes of the `AGENTS.md` at `path` holding `current`, and its new bytes when it is to be written.
fn decide(
    path: &Path,
    current: Option<&[u8]>,
    missing: Missing,
    import: bool,
) -> (Placement, Option<Vec<u8>>) {
    let markers = Markers::markdown(SAFETY_BLOCK);
    let block_in = |content: &str| {
        // The file is committed and read by whoever clones the workspace, so it names the program as every install
        // provides it, not as this run was invoked.
        let text = naming::render(eager_text(), COMMITTED);
        let mut body: Vec<&str> = text.split_terminator('\n').collect();
        if import && !imports_context(&strip(content, &markers)) {
            body.extend(["", CONTEXT_IMPORT]);
        }
        replace_or_insert(content, &markers, &body, Position::Prepend)
    };
    let conflict = |conflict| (Placement::Conflict(conflict), None);

    // Asked of the bytes first, so that a refresh finds no conflict in a file that cannot hold the block.
    let begin = markers.begin.as_bytes();
    if matches!(missing, Missing::Leave)
        && !current.is_some_and(|bytes| bytes.windows(begin.len()).any(|part| part == begin))
    {
        return (Placement::Absent, None);
    }
    let Some(bytes) = current else {
        return (Placement::Created, Some(block_in("").into_bytes()));
    };
    let Ok(content) = std::str::from_utf8(bytes) else {
        return conflict(Conflict::NotUtf8 { path: path.into() });
    };
    match (shape(content, &markers), missing) {
        (Shape::Malformed, _) => conflict(Conflict::MalformedBlock { path: path.into() }),
        // The marker's text is in the file, but on no line of its own.
        (Shape::Absent, Missing::Leave) => (Placement::Absent, None),
        (Shape::Absent, Missing::Place) | (Shape::One, _) => {
            let replacement = block_in(content);
            if replacement == content {
                (Placement::Unchanged, None)
            } else {
                (Placement::Updated, Some(replacement.into_bytes()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::imports_context;

    #[test]
    fn a_token_anywhere_in_a_line_imports() {
        for content in [
            "@AGENTS.winter.md\n",
            "  @./AGENTS.winter.md  \n",
            "- IMPORTANT: @AGENTS.winter.md — the generated declaration\n",
            "Read @AGENTS.winter.md first\n",
            "Read @AGENTS.winter.md.\n",
            "See @AGENTS.winter.md, then go on\n",
            "Mind `code` and then @AGENTS.winter.md\n",
        ] {
            assert!(imports_context(content), "{content:?}");
        }
    }

    #[test]
    fn a_longer_path_a_glued_token_or_a_code_span_does_not_import() {
        for content in [
            "@AGENTS.winter.md.bak\n",
            "@AGENTS.winter.mdx\n",
            "@AGENTS.winter.md/x\n",
            "x@AGENTS.winter.md\n",
            "mail@./AGENTS.winter.md\n",
            "Write `@AGENTS.winter.md` to import it\n",
            "Write ``a ` @AGENTS.winter.md`` to import it\n",
            "@AGENTS.md\n",
        ] {
            assert!(!imports_context(content), "{content:?}");
        }
    }

    #[test]
    fn an_unmatched_backtick_run_is_text() {
        assert!(imports_context("a ` stray, @AGENTS.winter.md\n"));
        assert!(imports_context("``a` @AGENTS.winter.md\n"));
    }

    #[test]
    fn a_fence_closes_only_with_its_character_at_its_length_or_longer() {
        for content in [
            "````markdown\n```\n@AGENTS.winter.md\n```\n````\n",
            "```\n~~~\n@AGENTS.winter.md\n",
            "~~~~\n~~~\n@AGENTS.winter.md\n",
            "```\n``` not a close\n@AGENTS.winter.md\n",
        ] {
            assert!(!imports_context(content), "{content:?}");
        }
        for content in [
            "````\n```\n`````\n@AGENTS.winter.md\n",
            "~~~\nexample\n~~~~ \n@AGENTS.winter.md\n",
            "``` a`b\n@AGENTS.winter.md\n",
        ] {
            assert!(imports_context(content), "{content:?}");
        }
    }
}
