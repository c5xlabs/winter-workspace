//! The list of every key that does something where the focus is: the screen's own, the bound actions, and those of
//! plugins.

use ratatui_core::layout::Rect;
use ratatui_core::style::Style;
use ratatui_core::terminal::Frame;
use ratatui_core::text::{Line, Span};
use ratatui_core::widgets::Widget;
use ratatui_widgets::block::{Block, Padding};
use ratatui_widgets::borders::Borders;
use ratatui_widgets::clear::Clear;
use ratatui_widgets::paragraph::Paragraph;

use super::keymap::actions;
use super::keymap::plugin_keys::keys_text;
use super::terminal::{Key, KeyCode, Modifiers};
use super::text::safe;
use super::widgets::{draw_scrollbar, reserve_scrollbar};
use super::{Dashboard, PALETTE, ScreenKind};

/// The widest the list is drawn.
const WIDTH: u16 = 84;

/// The keys a screen takes itself, which cannot be bound to something else.
fn own(kind: ScreenKind) -> &'static [(&'static str, &'static str)] {
    match kind {
        ScreenKind::Workspace => &[
            ("↑ ↓ ← → h j k l", "move the cursor"),
            ("pgup pgdn", "move a page"),
            ("home end", "go to the first or last column"),
            ("^home ^end", "go to the first or last row"),
            ("tab", "move between the table and the grid"),
        ],
        ScreenKind::Worktree => &[
            ("↑ ↓ ← →", "move the cursor, or scroll the graph"),
            ("pgup pgdn", "move a page"),
            (
                "home end",
                "go to the first or last column, or end of the graph",
            ),
            ("^home ^end", "go to the first or last repository"),
            ("tab", "move between the table and the graph"),
        ],
        ScreenKind::Standalone => &[
            ("↑ ↓ pgup pgdn", "scroll the graph"),
            ("home end", "go to the top or bottom"),
        ],
        ScreenKind::Services => &[
            ("↑ ↓ j k", "select a service, or scroll its log"),
            ("pgup pgdn home end", "move a page, or to the top or bottom"),
            (
                "tab",
                "move between the workspace's and the environments' services",
            ),
            ("⏎", "open the service's details"),
            ("← →", "in the details: scroll the log sideways"),
            ("f", "in the details: follow the log"),
            ("esc", "in the details: go back"),
            ("u d R", "start, stop, or restart the service"),
            ("r", "refresh"),
            ("q", "quit; in the details: go back"),
        ],
        ScreenKind::Agents => &[
            ("↑ ↓ ← → h j k l", "scroll"),
            ("pgup pgdn ^pgup ^pgdn", "scroll a page down or sideways"),
            ("home end", "go to the top or bottom"),
            ("q", "quit"),
        ],
        ScreenKind::History => &[
            ("↑ ↓ j k pgup pgdn", "move the cursor"),
            ("← → home end", "scroll sideways"),
            ("^home ^end", "go to the first or last row"),
            ("⏎", "open the entry"),
            ("p", "show the plugins"),
            ("c", "clear the list"),
            ("r", "refresh"),
            ("q esc", "close what is open; q in the list quits"),
        ],
        ScreenKind::Winter => &[],
    }
}

const EVERYWHERE: &[(&str, &str)] = &[("1 2 3 4 5", "go to a tab"), ("^c ^q", "quit")];

/// What each action does.
const ACTIONS: &[(&str, &str)] = &[
    ("workspace.refresh", "refresh"),
    ("workspace.fetch_all", "fetch every repository"),
    (
        "workspace.setup_all",
        "set up the workspace and its environments",
    ),
    ("workspace.pull_all", "pull every repository"),
    (
        "workspace.merge_all",
        "merge the main branch into every worktree",
    ),
    ("workspace.open_log", "open the diagnostics"),
    ("workspace.cycle_layout", "change the layout of the grid"),
    ("workspace.open_agent_matrix", "open the agent matrix"),
    ("app.quit", "quit"),
    ("worktree.open_detail", "open the repository or environment"),
    ("workspace.jump_prev", "move the focus up"),
    ("workspace.jump_next", "move the focus down"),
    ("worktree.refresh", "refresh"),
    ("worktree.open_log", "open the diagnostics"),
    ("worktree.back", "go back"),
    ("worktree.cursor_left", "scroll left"),
    ("worktree.cursor_down", "next repository, or scroll down"),
    ("worktree.cursor_up", "previous repository, or scroll up"),
    ("worktree.cursor_right", "scroll right"),
    ("standalone.refresh", "refresh"),
    ("standalone.open_log", "open the diagnostics"),
    ("standalone.back", "go back"),
    ("agent_matrix.refresh", "refresh"),
    ("agent_matrix.setup", "run setup"),
    ("jump.change_prev", "previous repository with changes"),
    ("jump.change_next", "next repository with changes"),
    ("jump.failure_prev", "previous failed service"),
    ("jump.failure_next", "next failed service"),
    ("jump.services", "services of the environment"),
    ("jump.environment", "environment of the service"),
    ("copy.path", "copy the path"),
    ("copy.branch", "copy the branch name"),
    ("copy.commit", "copy the latest commit id"),
    ("copy.environment", "copy the environment name"),
    (
        "copy.repository_address",
        "copy the repository's web address",
    ),
    ("copy.service_address", "copy the service's local address"),
    ("copy.log", "copy the visible log lines"),
    (
        "services.start_all",
        "start every service of the environment",
    ),
    (
        "services.stop_all",
        "stop every service of the environment, after a question",
    ),
    ("jump.top", "go to the top"),
    ("jump.bottom", "go to the bottom"),
    ("app.help", "show or close this list"),
];

/// The open list.
pub(super) struct Help {
    title: &'static str,
    sections: Vec<(&'static str, Vec<(String, String)>)>,
    top: usize,
    page: usize,
    total: usize,
}

impl Help {
    /// Takes `key`; whether the list stays open.
    pub(super) fn press(&mut self, key: Key) -> bool {
        let last = self.total.saturating_sub(self.page);
        if key.modifiers != Modifiers::default() {
            return true;
        }
        self.top = match key.code {
            KeyCode::Char('?' | 'q') | KeyCode::Esc => return false,
            KeyCode::Up | KeyCode::Char('k') => self.top.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.top + 1,
            KeyCode::PageUp => self.top.saturating_sub(self.page),
            KeyCode::PageDown => self.top + self.page,
            KeyCode::Home | KeyCode::Char('g') => 0,
            KeyCode::End | KeyCode::Char('G') => last,
            _ => self.top,
        }
        .min(last);
        true
    }

    pub(super) fn footer() -> Vec<(String, String)> {
        vec![
            ("j/k".into(), "Scroll".into()),
            ("?/esc".into(), "Close".into()),
        ]
    }

    fn lines(&self, width: usize) -> Vec<Line<'static>> {
        let keys = |entry: &(String, String)| Span::raw(entry.0.as_str()).width();
        let entries = || self.sections.iter().flat_map(|(_, entries)| entries);
        // Long keys go on a line of their own where the words beside them would have no room.
        let column = entries().map(keys).max().unwrap_or(0).min(width / 3);
        let room = width.saturating_sub(column + 2);
        let beside =
            |words: String| Line::from(vec![Span::raw(" ".repeat(column + 2)), Span::raw(words)]);
        let mut lines = Vec::new();
        for (title, entries) in &self.sections {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(Line::styled(*title, PALETTE.section()));
            for entry in entries {
                let wide = keys(entry);
                let shown = Span::styled(entry.0.clone(), PALETTE.accent());
                let mut words = broken(&entry.1, room).into_iter();
                if wide > column {
                    lines.push(Line::from(shown));
                } else {
                    let gap = Span::raw(" ".repeat(column + 2 - wide));
                    let first = Span::raw(words.next().unwrap_or_default());
                    lines.push(Line::from(vec![shown, gap, first]));
                }
                lines.extend(words.map(beside));
            }
        }
        lines
    }

    /// Draws the list over the middle of `area`.
    pub(super) fn draw(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let width = area.width.min(WIDTH);
        let lines = self.lines(usize::from(width.saturating_sub(5)));
        self.total = lines.len();
        let height = u16::try_from(self.total + 2)
            .unwrap_or(u16::MAX)
            .min(area.height);
        let place = Rect::new(
            area.x + (area.width - width) / 2,
            area.y + (area.height - height) / 2,
            width,
            height,
        );
        Clear.render(place, frame.buffer_mut());
        let block = Block::new()
            .borders(Borders::ALL)
            .border_style(Style::new().fg(PALETTE.primary))
            .title(Line::styled(self.title, PALETTE.accent()).centered())
            .padding(Padding::horizontal(1));
        let mut inner = block.inner(place);
        block.render(place, frame.buffer_mut());
        self.page = usize::from(inner.height);
        self.top = self.top.min(self.total.saturating_sub(self.page));
        let bar = reserve_scrollbar(&mut inner, 0, self.total, self.page);
        let shown: Vec<_> = lines.into_iter().skip(self.top).take(self.page).collect();
        Paragraph::new(shown).render(inner, frame.buffer_mut());
        draw_scrollbar(frame, bar, self.top);
    }
}

/// `text` in lines of at most `room` columns, broken between words. A longer word is left whole.
fn broken(text: &str, room: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("there is always a line");
        if line.is_empty() {
            line.push_str(word);
        } else if Span::raw(line.as_str()).width() + 1 + Span::raw(word).width() <= room {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.to_owned());
        }
    }
    lines
}

/// The keys of a sequence as they are typed, `yy` for `y y`, unless one of them has a name.
fn joined(keys: &str) -> String {
    if keys.split(' ').all(|key| key.chars().count() == 1) {
        keys.replace(' ', "")
    } else {
        keys.to_owned()
    }
}

fn title(kind: ScreenKind) -> &'static str {
    match kind {
        ScreenKind::Workspace => " Keys · Repositories ",
        ScreenKind::Worktree => " Keys · Environment ",
        ScreenKind::Standalone => " Keys · Repository ",
        ScreenKind::Services => " Keys · Services ",
        ScreenKind::Agents => " Keys · Agent Matrix ",
        ScreenKind::History => " Keys · Diagnostics ",
        ScreenKind::Winter => " Keys · Winter ",
    }
}

impl Dashboard<'_, '_, '_> {
    /// Opens the list of the keys that work where the focus is now.
    pub(super) fn open_help(&mut self) {
        let screen = &self.stack[self.active];
        let kind = screen.kind();
        let fixed = |keys: &[(&str, &str)]| -> Vec<(String, String)> {
            keys.iter()
                .map(|(keys, words)| ((*keys).to_owned(), (*words).to_owned()))
                .collect()
        };
        let bound = self
            .keys
            .bindings(kind)
            .into_iter()
            // As in the footer, a key the screen takes never reaches the action natively bound to it.
            .filter(|(keys, action, native)| {
                !(*native && screen.takes(keys[0]))
                    && (screen.handles(*action) || actions::yields(*action))
            })
            .filter_map(|(keys, action, _)| {
                let words = ACTIONS.iter().find(|(id, _)| *id == action.0)?.1;
                Some((joined(&keys_text(&keys)), words.to_owned()))
            })
            .collect();
        let plugins = self
            .keys
            .plugin_bindings(kind)
            .into_iter()
            .filter_map(|(keys, handle)| {
                Some((joined(&safe(&keys)), self.session.plugin_label(handle)?))
            })
            .collect();
        let sections = [
            ("Actions", bound),
            ("Plugins, for what is under the cursor", plugins),
            ("This screen", fixed(own(kind))),
            ("Everywhere", fixed(EVERYWHERE)),
        ];
        self.help = Some(Help {
            title: title(kind),
            sections: sections
                .into_iter()
                .filter(|(_, entries)| !entries.is_empty())
                .collect(),
            top: 0,
            page: 0,
            total: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use ratatui_core::backend::TestBackend;
    use ratatui_core::terminal::Terminal;

    use super::*;

    #[test]
    fn every_action_is_described_once() {
        let described: Vec<_> = ACTIONS.iter().map(|(id, _)| *id).collect();
        let listed: Vec<_> = actions::ACTIONS.iter().map(|action| action.id.0).collect();
        assert_eq!(described, listed);
    }

    #[test]
    fn words_that_do_not_fit_go_on_below() {
        assert_eq!(broken("a few short words", 11), ["a few short", "words"]);
        assert_eq!(broken("unbreakable is one", 6), ["unbreakable", "is one"]);
        assert_eq!(broken("", 0), [""]);
    }

    #[test]
    fn a_small_window_shows_every_entry_by_scrolling() {
        let press = |code| Key {
            code,
            modifiers: Modifiers::default(),
        };
        let entry = |keys: &str, words: &str| (keys.to_owned(), words.to_owned());
        let mut help = Help {
            title: title(ScreenKind::Workspace),
            sections: vec![
                (
                    "Actions",
                    vec![entry("g s", "one"), entry("a much longer key", "two")],
                ),
                ("Everywhere", vec![entry("^c", "three")]),
            ],
            top: 0,
            page: 0,
            total: 0,
        };
        let mut terminal = Terminal::new(TestBackend::new(26, 6)).expect("a terminal");
        let mut shown = |help: &mut Help| {
            let drawn = terminal.draw(|frame| help.draw(frame, frame.area()));
            format!("{:?}", drawn.expect("a frame").buffer)
        };
        let first = shown(&mut help);
        assert!(
            first.contains("g s      one") && !first.contains("three"),
            "{first}"
        );
        assert!(help.press(press(KeyCode::Down)));
        assert!(shown(&mut help).contains("         two"));
        assert!(help.press(press(KeyCode::Char('G'))));
        let last = shown(&mut help);
        assert!(
            last.contains("^c       three") && !last.contains("one"),
            "{last}"
        );
        // A window with no room at all draws nothing and still closes.
        let mut none = Terminal::new(TestBackend::new(1, 1)).expect("a terminal");
        none.draw(|frame| help.draw(frame, frame.area()))
            .expect("a frame");
        assert!(!help.press(press(KeyCode::Esc)));
    }
}
