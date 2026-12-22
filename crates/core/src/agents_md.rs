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
/// With `import`, the block ends with [`CONTEXT_IMPORT`], unless a line outside the block imports the file
/// already.
pub fn place(writer: &dyn WriteFiles, root: &Path, import: bool) -> io::Result<Placement> {
    write_block(writer, root, Missing::Place, import)
}

/// Replaces the safety block `<root>/AGENTS.md` holds with the current one, `import` as for [`place`]. A file
/// without the block is left alone, whatever else it holds, and none is created.
pub fn refresh(writer: &dyn WriteFiles, root: &Path, import: bool) -> io::Result<Placement> {
    write_block(writer, root, Missing::Leave, import)
}

/// Whether a line of `content` outside a fenced code block, trimmed, is [`CONTEXT_IMPORT`]. A fence opens on a line
/// that begins with three backticks or tildes and closes on the next line that begins with the same three; a fence
/// left open runs to the end.
pub(crate) fn imports_context(content: &str) -> bool {
    let mut fence: Option<&str> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        let opens = ["```", "~~~"]
            .into_iter()
            .find(|marker| trimmed.starts_with(marker));
        match (fence, opens) {
            (None, Some(marker)) => fence = Some(marker),
            (Some(open), Some(marker)) if open == marker => fence = None,
            (None, None) if trimmed == CONTEXT_IMPORT => return true,
            _ => {}
        }
    }
    false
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
