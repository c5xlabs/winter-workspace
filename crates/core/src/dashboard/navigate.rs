//! Moving between the screens by what they name: from an environment to its services and back.

use std::sync::Arc;
use std::time::Duration;

use super::copy::What;
use super::detail::WorktreeDetail;
use super::keys::ActionId;
use super::selection::FocusIdentity;
use super::tabs::Tab;
use super::terminal::{Key, KeyCode, Modifiers};
use super::{Dashboard, Notice, ScreenKind, Session, Severity, Transition, next_screen_id};

/// How long the word on what a key did stays.
const LASTS: Duration = Duration::from_secs(4);

impl Session<'_> {
    /// Says why a key did nothing.
    pub(super) fn refuse(&mut self, text: impl Into<String>) {
        let notice = Notice {
            hidden_on: None,
            severity: Severity::Warning,
            title: None,
            text: text.into(),
            batch: None,
        };
        self.renew(notice, LASTS);
    }

    /// Shows `notice` for `lasts`. One of the same words that is still shown gives way, so that a repeated key does
    /// not fill the screen.
    pub(super) fn renew(&mut self, notice: Notice, lasts: Duration) {
        self.notices.held.retain(|(_, held)| *held != notice);
        self.notices.notify(self.clock.monotonic(), notice, lasts);
    }
}

impl Dashboard<'_, '_, '_> {
    /// Performs `action`: here when it concerns more than the active screen, else on that screen.
    pub(super) fn perform(&mut self, action: ActionId) -> Transition {
        let Some(top) = self.stack.get_mut(self.active) else {
            return Transition::Stay;
        };
        let done = match action.0 {
            _ if let Some(what) = What::of(action) => self.copy(what),
            "app.help" => {
                self.open_help();
                Ok(())
            }
            "jump.top" => return self.go_to_end(KeyCode::Home),
            "jump.bottom" => return self.go_to_end(KeyCode::End),
            "jump.services" => self.open_services(),
            "jump.environment" => self.open_environment(),
            _ => return top.on_action(action, &mut self.session, &mut self.work),
        };
        if let Err(why) = done {
            self.session.refuse(why);
        }
        Transition::Stay
    }

    /// Goes to the first or last row of what has the focus, by the screen's own key for it: the one with Ctrl where the
    /// plain one moves sideways.
    fn go_to_end(&mut self, code: KeyCode) -> Transition {
        let top = &mut self.stack[self.active];
        let mut key = Key {
            code,
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
        };
        key.modifiers.ctrl = top.takes(key);
        top.on_key(key, &mut self.session, &mut self.work)
            .unwrap_or(Transition::Stay)
    }

    fn at(&self, kind: ScreenKind) -> Option<usize> {
        self.stack.iter().position(|screen| screen.kind() == kind)
    }

    /// The environment the active screen's focus names.
    fn environment(&self) -> Option<String> {
        match self.stack.get(self.active)?.focus_identity() {
            FocusIdentity::Environment { environment }
            | FocusIdentity::Worktree { environment, .. } => Some(environment),
            FocusIdentity::None | FocusIdentity::Workspace | FocusIdentity::Table { .. } => None,
        }
    }

    /// Opens the Services page on the environment in focus.
    fn open_services(&mut self) -> Result<(), String> {
        let name = self
            .environment()
            .ok_or_else(|| "Select an environment to see its services".to_owned())?;
        if let Some(index) = self.at(ScreenKind::Services) {
            self.stack[index].reveal_environment(&name, &mut self.work)?;
            self.apply(Transition::Select(Tab::Services));
        }
        Ok(())
    }

    /// Goes to the environment of the service in focus: its detail when an environment's detail is open, else its
    /// place on the overview.
    fn open_environment(&mut self) -> Result<(), String> {
        let name = self
            .environment()
            .ok_or_else(|| "The selected service belongs to no environment".to_owned())?;
        if let Some(index) = self.at(ScreenKind::Workspace) {
            self.stack[index].reveal_environment(&name, &mut self.work)?;
        }
        if let Some(index) = self.at(ScreenKind::Standalone) {
            let now = self.session.clock.monotonic();
            self.stack.remove(index).hidden(now, &mut self.work);
        }
        if let Some(index) = self.at(ScreenKind::Worktree) {
            self.show_detail(index, &name);
        }
        self.active = 0;
        self.apply(Transition::Select(Tab::Dashboard));
        Ok(())
    }

    /// Has the environment detail at `index` be of `environment`, on the repository it is on.
    fn show_detail(&mut self, index: usize, environment: &str) {
        let repository = match self.stack[index].focus_identity() {
            FocusIdentity::Worktree {
                environment: shown, ..
            }
            | FocusIdentity::Environment { environment: shown }
                if shown == environment =>
            {
                return;
            }
            FocusIdentity::Worktree { repository, .. } => repository,
            _ => String::new(),
        };
        let detail = WorktreeDetail::new(
            next_screen_id(),
            environment,
            &repository,
            Arc::new(self.session.launch.clone()),
            &self.session.plugins,
        );
        let now = self.session.clock.monotonic();
        std::mem::replace(&mut self.stack[index], Box::new(detail)).hidden(now, &mut self.work);
        self.sync_visibility();
    }
}
