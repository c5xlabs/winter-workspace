//! The remappable actions, in binding and footer order.

use crate::dashboard::{ScreenKind, keys::ActionId};

pub(crate) struct Action {
    pub id: ActionId,
    pub screen: ScreenKind,
    /// The other screens the binding applies on, after the bindings of their own.
    pub also: &'static [ScreenKind],
    /// Empty for actions available only through an explicit user binding.
    pub default: &'static str,
    /// The label in the row of keys, for the few actions a screen is mostly used for. The list of keys has them all.
    pub footer: Option<&'static str>,
    /// Whether the binding gives way where another claims its keys: any plugin action's, and at its default keys
    /// also one the configuration sets.
    pub yields: bool,
}

impl Action {
    /// Whether the binding applies on `screen`.
    pub(crate) fn applies(&self, screen: ScreenKind) -> bool {
        self.screen == screen || self.also.contains(&screen)
    }
}

/// Whether the binding of `id` gives way to a plugin's on the same keys.
pub(crate) fn yields(id: ActionId) -> bool {
    ACTIONS
        .iter()
        .any(|action| action.id == id && action.yields)
}

pub(crate) const EXTENSION_PREFIX: &str = "plugin.";

const fn action(
    id: &'static str,
    screen: ScreenKind,
    default: &'static str,
    footer: Option<&'static str>,
) -> Action {
    Action {
        id: ActionId(id),
        screen,
        also: &[],
        default,
        footer,
        yields: false,
    }
}

/// An action of several screens that gives way to the bindings of plugins.
const fn shared(id: &'static str, screens: &'static [ScreenKind], default: &'static str) -> Action {
    let [screen, also @ ..] = screens else {
        panic!("an action applies on a screen");
    };
    Action {
        also,
        yields: true,
        ..action(id, *screen, default, None)
    }
}

const fn jump(id: &'static str, default: &'static str) -> Action {
    Action {
        also: &[Worktree, Agents],
        ..action(id, Workspace, default, None)
    }
}

use ScreenKind::{Agents, History, Services, Standalone, Workspace, Worktree};
pub(crate) const ACTIONS: &[Action] = &[
    action("workspace.refresh", Workspace, "r", None),
    action("workspace.fetch_all", Workspace, "F", Some("Fetch all")),
    action("workspace.setup_all", Workspace, "I", None),
    action("workspace.pull_all", Workspace, "P", Some("Pull all")),
    action("workspace.merge_all", Workspace, "M", None),
    action("workspace.open_log", Workspace, "", None),
    action("workspace.cycle_layout", Workspace, "t", None),
    action("workspace.open_agent_matrix", Workspace, "", None),
    action("app.quit", Workspace, "q", Some("Quit")),
    action("worktree.open_detail", Workspace, "<enter>", None),
    jump("workspace.jump_prev", "<C-k>"),
    jump("workspace.jump_next", "<C-j>"),
    action("worktree.refresh", Worktree, "r", Some("Refresh")),
    action("worktree.open_log", Worktree, "", None),
    action("worktree.back", Worktree, "q", Some("Back")),
    action("worktree.cursor_left", Worktree, "h", None),
    action("worktree.cursor_down", Worktree, "j", None),
    action("worktree.cursor_up", Worktree, "k", None),
    action("worktree.cursor_right", Worktree, "l", None),
    action("standalone.refresh", Standalone, "r", Some("Refresh")),
    action("standalone.open_log", Standalone, "", None),
    action("standalone.back", Standalone, "q", Some("Back")),
    action("agent_matrix.refresh", Agents, "r", Some("Refresh")),
    action("agent_matrix.setup", Agents, "I", Some("setup")),
    shared("jump.change_prev", &[Workspace, Worktree], "[c"),
    shared("jump.change_next", &[Workspace, Worktree], "]c"),
    shared("jump.failure_prev", &[Services], "[f"),
    shared("jump.failure_next", &[Services], "]f"),
    shared("jump.services", &[Workspace, Worktree], "gs"),
    shared("jump.environment", &[Services], "ge"),
    shared(
        "copy.path",
        &[Workspace, Worktree, Standalone, Services],
        "yy",
    ),
    shared("copy.branch", CHECKOUTS, "yb"),
    shared("copy.commit", CHECKOUTS, "yc"),
    shared("copy.environment", ENVIRONMENTS, "ye"),
    shared("copy.repository_address", CHECKOUTS, "yr"),
    shared("copy.service_address", &[Services], "yu"),
    shared("copy.log", &[Services], "yl"),
    shared("services.start_all", &[Services], "U"),
    shared("services.stop_all", &[Services], "X"),
    shared("jump.top", EVERYWHERE, "gg"),
    shared("jump.bottom", EVERYWHERE, "G"),
    Action {
        footer: Some("Keys"),
        ..shared("app.help", EVERYWHERE, "?")
    },
];

/// Every screen but Winter, which shows no notices.
const EVERYWHERE: &[ScreenKind] = &[Workspace, Worktree, Standalone, Services, Agents, History];

/// The screens that show a checkout.
const CHECKOUTS: &[ScreenKind] = &[Workspace, Worktree, Standalone];

/// The screens that name an environment.
const ENVIRONMENTS: &[ScreenKind] = &[Workspace, Worktree, Services];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::keymap::spec::{parse, parse_leader};

    #[test]
    fn registry_has_the_ordered_actions_and_parseable_defaults() {
        let expected = [
            ("workspace.refresh", Workspace, "r", None),
            ("workspace.fetch_all", Workspace, "F", Some("Fetch all")),
            ("workspace.setup_all", Workspace, "I", None),
            ("workspace.pull_all", Workspace, "P", Some("Pull all")),
            ("workspace.merge_all", Workspace, "M", None),
            ("workspace.open_log", Workspace, "", None),
            ("workspace.cycle_layout", Workspace, "t", None),
            ("workspace.open_agent_matrix", Workspace, "", None),
            ("app.quit", Workspace, "q", Some("Quit")),
            ("worktree.open_detail", Workspace, "<enter>", None),
            ("workspace.jump_prev", Workspace, "<C-k>", None),
            ("workspace.jump_next", Workspace, "<C-j>", None),
            ("worktree.refresh", Worktree, "r", Some("Refresh")),
            ("worktree.open_log", Worktree, "", None),
            ("worktree.back", Worktree, "q", Some("Back")),
            ("worktree.cursor_left", Worktree, "h", None),
            ("worktree.cursor_down", Worktree, "j", None),
            ("worktree.cursor_up", Worktree, "k", None),
            ("worktree.cursor_right", Worktree, "l", None),
            ("standalone.refresh", Standalone, "r", Some("Refresh")),
            ("standalone.open_log", Standalone, "", None),
            ("standalone.back", Standalone, "q", Some("Back")),
            ("agent_matrix.refresh", Agents, "r", Some("Refresh")),
            ("agent_matrix.setup", Agents, "I", Some("setup")),
            ("jump.change_prev", Workspace, "[c", None),
            ("jump.change_next", Workspace, "]c", None),
            ("jump.failure_prev", Services, "[f", None),
            ("jump.failure_next", Services, "]f", None),
            ("jump.services", Workspace, "gs", None),
            ("jump.environment", Services, "ge", None),
            ("copy.path", Workspace, "yy", None),
            ("copy.branch", Workspace, "yb", None),
            ("copy.commit", Workspace, "yc", None),
            ("copy.environment", Workspace, "ye", None),
            ("copy.repository_address", Workspace, "yr", None),
            ("copy.service_address", Services, "yu", None),
            ("copy.log", Services, "yl", None),
            ("services.start_all", Services, "U", None),
            ("services.stop_all", Services, "X", None),
            ("jump.top", Workspace, "gg", None),
            ("jump.bottom", Workspace, "G", None),
            ("app.help", Workspace, "?", Some("Keys")),
        ];
        let actual: Vec<_> = ACTIONS
            .iter()
            .map(|a| (a.id.0, a.screen, a.default, a.footer))
            .collect();
        assert_eq!(actual, expected);
        let leader = parse_leader("\\").unwrap();
        for action in ACTIONS {
            assert!(
                action.default.is_empty() || parse(action.default, &leader).is_ok(),
                "{}",
                action.id.0
            );
        }
    }

    #[test]
    fn the_defaults_of_a_screen_never_claim_the_same_keys() {
        let leader = parse_leader("\\").unwrap();
        for &screen in EVERYWHERE {
            let bound: Vec<_> = ACTIONS
                .iter()
                .filter(|action| action.applies(screen) && !action.default.is_empty())
                .map(|action| (action.id.0, parse(action.default, &leader).unwrap().keys))
                .collect();
            for (id, keys) in &bound {
                for (other, longer) in &bound {
                    assert!(
                        id == other || !longer.starts_with(keys),
                        "{id} and {other} on {screen:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_dashboard_topic_tables_every_action_with_its_screen_default_and_label() {
        let topic = crate::topics::find("dashboard", "w").unwrap().text;
        let (_, section) = topic.split_once("\n## Keybindings\n").unwrap();
        let section = section
            .split_once("\n## ")
            .map_or(section, |(body, _)| body);
        // Cells are trimmed, so that a formatter may pad the columns. The header and its separator are no action.
        let rows: Vec<Vec<&str>> = section
            .lines()
            .filter(|line| line.starts_with('|'))
            .skip(2)
            .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
            .collect();
        let expected: Vec<Vec<String>> = ACTIONS
            .iter()
            .map(|action| {
                let name = |screen: &ScreenKind| match screen {
                    Workspace => "Workspace",
                    Worktree => "Environment",
                    Standalone => "Repository",
                    Agents => "Agent view",
                    Services => "Services",
                    History => "Diagnostics",
                    ScreenKind::Winter => unreachable!("no action is bound there"),
                };
                let screens: Vec<&str> = std::iter::once(&action.screen)
                    .chain(action.also)
                    .map(name)
                    .collect();
                vec![
                    format!("`{}`", action.id.0),
                    screens.join(", "),
                    format!("`{}`", action.default),
                    action.footer.unwrap_or("none").to_owned(),
                ]
            })
            .collect();
        assert_eq!(rows, expected);
    }
}
