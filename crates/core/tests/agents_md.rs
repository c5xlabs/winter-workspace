//! The eager safety block of `AGENTS.md`, and the import of `AGENTS.winter.md` it holds.

use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use winter_workspace_core::{
    CONTEXT_IMPORT, Conflict, OsFiles, Placement, SAFETY_BLOCK, place, refresh, safety_text,
};
use winter_workspace_test_support::TempTree;

const BEGIN: &str = "<!-- >>> winter-workspace/safety (managed by winter) -->";
const END: &str = "<!-- <<< winter-workspace/safety -->";

type Entry = fn(&OsFiles, &Path) -> io::Result<Placement>;

const PLACE: Entry = |files, root| place(files, root, false);
const REFRESH: Entry = |files, root| refresh(files, root, false);
const IMPORT: Entry = |files, root| refresh(files, root, true);

fn current_block() -> String {
    format!("{BEGIN}\n{}{END}\n", safety_text("winter workspace"))
}

/// A tree whose workspace holds `name` with `content`.
fn holding(name: &str, content: &[u8]) -> (TempTree, PathBuf) {
    let tree = TempTree::new().expect("a tree");
    let path = tree.workspace_dir().join(name);
    fs::write(&path, content).expect("a file");
    (tree, path)
}

/// Runs `act` on a workspace whose `name` holds `content`, and asserts that the file was not written: its
/// bytes are the same, and it is the same file, which a replacement would not be.
fn untouched<T>(name: &str, content: &[u8], act: impl FnOnce(&Path) -> T) -> (T, PathBuf) {
    let (tree, path) = holding(name, content);
    let before = fs::metadata(&path).expect("the file").ino();

    let answer = act(&tree.workspace_dir());

    assert_eq!(fs::read(&path).expect("the file"), content);
    assert_eq!(fs::metadata(&path).expect("the file").ino(), before);
    (answer, path)
}

/// What `entry` answers over an `AGENTS.md` holding `content`, and what the file holds afterwards.
fn written(entry: Entry, content: &str) -> (Placement, String) {
    let (tree, path) = holding("AGENTS.md", content.as_bytes());
    let placement = entry(&OsFiles, &tree.workspace_dir()).expect("an update");
    (placement, fs::read_to_string(path).expect("the file"))
}

#[test]
fn the_block_is_named_and_its_body_is_the_eager_text_line_for_line() {
    let tree = TempTree::new().expect("a tree");

    place(&OsFiles, &tree.workspace_dir(), false).expect("an update");

    let text = fs::read_to_string(tree.workspace_dir().join("AGENTS.md")).expect("the file");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(SAFETY_BLOCK, "winter-workspace/safety");
    assert_eq!(lines.first(), Some(&BEGIN));
    assert_eq!(lines.last(), Some(&END));
    assert_eq!(
        lines[1..lines.len() - 1],
        safety_text("winter workspace").lines().collect::<Vec<_>>()
    );
}

#[test]
fn place_in_an_empty_directory_writes_the_block_alone() {
    let tree = TempTree::new().expect("a tree");

    let placement = place(&OsFiles, &tree.workspace_dir(), false).expect("an update");

    assert_eq!(placement, Placement::Created);
    assert_eq!(
        fs::read_to_string(tree.workspace_dir().join("AGENTS.md")).expect("the file"),
        current_block()
    );
}

#[test]
fn place_prepends_the_block_and_one_blank_line_and_keeps_every_other_byte() {
    let own = "# Mine\r\n\n  indented \t\n\n\nlast, with no newline";

    let (placement, text) = written(PLACE, own);

    assert_eq!(placement, Placement::Updated);
    // The final newline is the one thing added after the user's text.
    assert_eq!(text, format!("{}\n{own}\n", current_block()));
}

#[test]
fn a_current_block_is_not_written() {
    let content = format!("above\n\n{}\nbelow\n", current_block());

    for entry in [PLACE, REFRESH] {
        let (placement, _) = untouched("AGENTS.md", content.as_bytes(), |root| {
            entry(&OsFiles, root).expect("an update")
        });

        assert_eq!(placement, Placement::Unchanged);
    }
}

#[test]
fn an_outdated_block_is_replaced_alone() {
    let content = format!("above\r\n\n{BEGIN}\nold rule\n{END}\n\n\nbelow\t\n");

    for entry in [PLACE, REFRESH] {
        let (placement, text) = written(entry, &content);

        assert_eq!(placement, Placement::Updated);
        assert_eq!(text, format!("above\r\n\n{}\n\nbelow\t\n", current_block()));
    }
}

#[test]
fn a_malformed_block_is_a_conflict_and_is_not_written() {
    let block = current_block();
    for content in [
        format!("above\n{BEGIN}\nrule\nbelow\n"),
        format!("{END}\n{BEGIN}\n"),
        format!("{block}\n{block}"),
    ] {
        for entry in [PLACE, REFRESH] {
            let (placement, path) = untouched("AGENTS.md", content.as_bytes(), |root| {
                entry(&OsFiles, root).expect("an update")
            });

            assert_eq!(
                placement,
                Placement::Conflict(Conflict::MalformedBlock { path }),
                "{content:?}"
            );
        }
    }
}

#[test]
fn content_that_is_not_utf_8_is_a_conflict_and_is_not_written() {
    let content = [b"\xff\n".as_slice(), current_block().as_bytes()].concat();

    for entry in [PLACE, REFRESH] {
        let (placement, path) = untouched("AGENTS.md", &content, |root| {
            entry(&OsFiles, root).expect("an update")
        });

        assert_eq!(placement, Placement::Conflict(Conflict::NotUtf8 { path }));
    }

    let (placement, path) = untouched("AGENTS.md", b"\xff\n", |root| {
        place(&OsFiles, root, false).expect("an update")
    });
    assert_eq!(placement, Placement::Conflict(Conflict::NotUtf8 { path }));
}

#[test]
fn refresh_creates_no_agents_file() {
    let tree = TempTree::new().expect("a tree");

    let placement = refresh(&OsFiles, &tree.workspace_dir(), false).expect("an update");

    assert_eq!(placement, Placement::Absent);
    assert!(!tree.workspace_dir().join("AGENTS.md").exists());
}

#[test]
fn refresh_leaves_a_file_without_the_begin_marker_line() {
    for content in [
        b"".as_slice(),
        b"# Mine\n",
        b"\xff not text\n",
        b"<!-- <<< winter-workspace/safety -->\n",
        b"The block starts at `<!-- >>> winter-workspace/safety (managed by winter) -->`.\n",
    ] {
        let (placement, _) = untouched("AGENTS.md", content, |root| {
            refresh(&OsFiles, root, false).expect("an update")
        });

        assert_eq!(placement, Placement::Absent, "{content:?}");
    }
}

/// The block holding the eager text and then the import of `AGENTS.winter.md`.
fn importing_block() -> String {
    format!(
        "{BEGIN}\n{}\n{CONTEXT_IMPORT}\n{END}\n",
        safety_text("winter workspace")
    )
}

#[test]
fn place_with_the_import_ends_the_block_with_it() {
    let tree = TempTree::new().expect("a tree");

    let placement = place(&OsFiles, &tree.workspace_dir(), true).expect("an update");

    assert_eq!(placement, Placement::Created);
    assert_eq!(CONTEXT_IMPORT, "@AGENTS.winter.md");
    assert_eq!(
        fs::read_to_string(tree.workspace_dir().join("AGENTS.md")).expect("the file"),
        importing_block()
    );
}

#[test]
fn refresh_adds_and_removes_the_import_inside_the_block_alone() {
    let mine = "# Mine\n\nkeep\r\nthis\n";
    let without = format!("{}\n{mine}", current_block());
    let with = format!("{}\n{mine}", importing_block());

    assert_eq!(
        written(IMPORT, &without),
        (Placement::Updated, with.clone())
    );
    assert_eq!(written(IMPORT, &with), (Placement::Unchanged, with.clone()));
    assert_eq!(
        written(REFRESH, &with),
        (Placement::Updated, without.clone())
    );
}

#[test]
fn an_import_the_user_wrote_outside_the_block_is_not_repeated() {
    for mine in ["@AGENTS.winter.md\n", "# Mine\n  @AGENTS.winter.md\n"] {
        let alone = format!("{}\n{mine}", current_block());
        let doubled = format!("{}\n{mine}", importing_block());

        assert_eq!(
            written(IMPORT, &alone),
            (Placement::Unchanged, alone.clone()),
            "{mine:?}"
        );
        assert_eq!(
            written(IMPORT, &doubled),
            (Placement::Updated, alone.clone()),
            "{mine:?}"
        );
    }
}

#[test]
fn an_import_inside_a_fenced_block_is_not_an_import() {
    for mine in [
        "```markdown\n@AGENTS.winter.md\n```\n",
        "~~~\n@AGENTS.winter.md\n~~~\n",
        "```\n@AGENTS.winter.md\n",
    ] {
        let alone = format!("{}\n{mine}", current_block());
        let imported = format!("{}\n{mine}", importing_block());

        assert_eq!(
            written(IMPORT, &alone),
            (Placement::Updated, imported),
            "{mine:?}"
        );
    }
    let after = format!(
        "{}\n```\nexample\n```\n@AGENTS.winter.md\n",
        current_block()
    );
    assert_eq!(
        written(IMPORT, &after),
        (Placement::Unchanged, after.clone())
    );
}

#[test]
fn refresh_with_the_import_still_creates_no_block() {
    for content in ["", "# Mine\n"] {
        let (placement, _) = untouched("AGENTS.md", content.as_bytes(), |root| {
            refresh(&OsFiles, root, true).expect("an update")
        });

        assert_eq!(placement, Placement::Absent, "{content:?}");
    }
}

/// A workspace `AGENTS.md` that imports `AGENTS.winter.md` from a list item, as the files written by hand do.
const LISTED_IMPORT: &str = include_str!("data/workspace-agents.md");

#[test]
fn an_import_in_a_list_item_is_an_import() {
    assert!(LISTED_IMPORT.contains("\n- IMPORTANT: @AGENTS.winter.md — "));
    let begin = LISTED_IMPORT.find(BEGIN).expect("the block begins");
    let end = LISTED_IMPORT.find(END).expect("the block ends") + END.len() + 1;
    let expected = format!(
        "{}{}{}",
        &LISTED_IMPORT[..begin],
        current_block(),
        &LISTED_IMPORT[end..]
    );

    assert_eq!(
        written(IMPORT, LISTED_IMPORT),
        (Placement::Updated, expected.clone())
    );
    assert_eq!(written(IMPORT, &expected), (Placement::Unchanged, expected));
}

#[test]
fn an_import_example_in_a_longer_fence_is_not_an_import() {
    let mine = "````markdown\n```\n@AGENTS.winter.md\n```\n````\n";
    let alone = format!("{}\n{mine}", current_block());

    assert_eq!(
        written(IMPORT, &alone),
        (Placement::Updated, format!("{}\n{mine}", importing_block()))
    );
}
