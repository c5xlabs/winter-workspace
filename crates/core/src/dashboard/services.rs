//! Service inventory. Only an explicit key can request a single-service lifecycle operation.

mod actions;
pub(super) mod badges;
mod collect;
mod detail;
mod inventory;
mod jumps;
mod logs;
mod metrics;
mod table;
mod whole;

use std::path::PathBuf;
use std::time::Duration;

use ratatui_core::layout::{Alignment, Constraint, Layout, Margin, Rect};
use ratatui_core::style::{Color, Modifier, Style};
use ratatui_core::terminal::Frame;
use ratatui_core::text::{Line, Span};
use ratatui_widgets::paragraph::{Paragraph, Wrap};

use super::copy::{Location, Served, Subject};
use super::plugin_manifest::Scope;
use super::selection::FocusIdentity;
use super::work::{Done, Outcome, Work, WorkKind};
use super::{
    ActionId, Key, KeyCode, Modifiers, PALETTE, Screen, ScreenKind, Session, Transition,
    next_screen_id, safe,
};
use crate::scope_env::WORKSPACE_SCOPE;
use crate::services::provider::{Backend, Health, ServiceStatus, State};
use table::Section;
use whole::Change;

const INTERVAL: Duration = Duration::from_secs(5);
const HEADERS: [&str; 8] = [
    "", "Service", "Provider", "State", "Health", "Ports", "CPU", "RAM",
];
const STATES: [(&str, &str, Color); 4] = [
    ("running", "run", Color::Green),
    ("stopped", "off", Color::Yellow),
    ("unknown", "?", Color::LightMagenta),
    ("unavailable", "n/a", Color::LightRed),
];

fn legend() -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (name, _, color)) in STATES.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(name, Style::new().fg(color)));
    }
    Line::from(spans)
}

pub(crate) enum Update {
    Status(Snapshot),
    ObserverEnded,
    Action(actions::Completion),
}

#[derive(Default)]
pub(crate) struct Snapshot {
    root: PathBuf,
    rows: Vec<Row>,
    problems: Vec<Problem>,
    warning: Option<String>,
}

#[derive(PartialEq, Eq)]
struct Problem {
    message: String,
    project: Option<String>,
}

struct Row {
    scope: String,
    backend: Backend,
    declared: bool,
    foreign: bool,
    utility: bool,
    status: ServiceStatus,
    unavailable: Option<String>,
    session: Option<String>,
    client: inventory::ClientRoute,
    sampling_suspended: bool,
    usage: Option<metrics::Usage>,
    sample_at: Option<Duration>,
    pid: Option<u32>,
    config: Option<detail::Config>,
}

fn clean(text: &str) -> String {
    safe(text).replace('\n', " ")
}

impl Row {
    fn category(&self) -> usize {
        if self.unavailable.is_some() {
            return 3;
        }
        match self.status.state {
            State::Running => 0,
            State::Stopped => 1,
            State::Unknown => 2,
        }
    }

    fn key(&self) -> (bool, &str, &str, Backend, Option<&str>) {
        (
            self.scope != WORKSPACE_SCOPE,
            &self.scope,
            &self.status.name,
            self.backend,
            self.status.handle.as_deref(),
        )
    }

    fn cells(&self) -> [Span<'static>; 8] {
        let provider = match self.backend {
            Backend::Docker => "Docker",
            Backend::Tmux => "tmux",
            Backend::ProcessCompose => "Process Compose",
        };
        let muted = Style::new().add_modifier(Modifier::DIM);
        let good = Style::new().fg(Color::Green);
        let (label, _, color) = STATES[self.category()];
        let state = Span::styled(label, Style::new().fg(color));
        let health = match (self.status.state, self.status.health) {
            (State::Running, Health::Healthy) => Span::styled("healthy", good),
            (State::Running, Health::Unhealthy) => {
                Span::styled("unhealthy", Style::new().fg(Color::LightRed))
            }
            _ => Span::styled("—", muted),
        };
        let ports = if self.status.ports.is_empty() {
            Span::styled("—", muted)
        } else {
            Span::raw(
                self.status
                    .ports
                    .iter()
                    .map(u16::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            )
        };
        let (cpu, ram) = match &self.usage {
            Some(usage) => (Span::raw(usage.cpu.clone()), Span::raw(usage.ram.clone())),
            None => (Span::styled("—", muted), Span::styled("—", muted)),
        };
        let name = clean(&self.status.name);
        let (prefix, service) = if self.scope == WORKSPACE_SCOPE {
            (Span::default(), Span::raw(name))
        } else {
            (
                Span::styled(format!("{}/", clean(&self.scope)), muted),
                Span::styled(name, Style::new().add_modifier(Modifier::BOLD)),
            )
        };
        [
            prefix,
            service,
            Span::raw(provider),
            state,
            health,
            ports,
            cpu,
            ram,
        ]
    }
}

const BUSY: &str = "Wait for the current workspace operation to finish";

enum Phase {
    Idle,
    Reading,
    Acting(String),
}

pub(super) struct Services {
    id: u64,
    data: Snapshot,
    sections: [Section; 2],
    focus: usize,
    phase: Phase,
    metrics: metrics::Observers,
    inventory_dirty: bool,
    table_changed: bool,
    detail: Option<detail::Detail>,
    due: Duration,
    stale: bool,
    feedback: Option<(Duration, Line<'static>)>,
    /// What is to be stopped once the user agrees. No status is read meanwhile, so what is asked about is what is shown.
    asked: Option<whole::Whole>,
}

impl Services {
    pub(super) fn new() -> Self {
        Self {
            id: next_screen_id(),
            data: Snapshot::default(),
            sections: [Section::new(true), Section::new(false)],
            focus: 0,
            phase: Phase::Idle,
            metrics: metrics::Observers::default(),
            inventory_dirty: false,
            table_changed: false,
            detail: None,
            due: Duration::ZERO,
            stale: false,
            feedback: None,
            asked: None,
        }
    }

    fn replace(&mut self, data: Snapshot, session: &mut Session<'_>) {
        for problem in data.problems.iter().rev() {
            if !self.data.problems.contains(problem) {
                super::history::service_problem(session, &problem.message);
            }
        }
        self.stale =
            !data.problems.is_empty() && data.rows.is_empty() && !self.data.rows.is_empty();
        if self.stale {
            self.data.problems = data.problems;
            return;
        }
        self.data = data;
    }

    fn switch(&mut self) {
        if !self.sections[1 - self.focus].is_empty() {
            self.focus = 1 - self.focus;
        }
    }

    fn selected(&self) -> Option<&Row> {
        if let Some(detail) = &self.detail {
            return detail.row(&self.data);
        }
        self.sections[self.focus].selected(&self.data.rows)
    }

    fn rebuild(&mut self) {
        // Keep the original cursor and viewport frozen until Esc. Rebuild once
        // against the latest inventory using the section's identity restoration.
        if self.detail.is_none() {
            self.inventory_dirty = false;
            for section in &mut self.sections {
                section.rebuild(&self.data.rows);
            }
            if self.sections[self.focus].is_empty() {
                self.switch();
            }
        }
    }

    // The inventory owns the sole status poll and sampler for the session.
    // Background samples need no table formatting until the next visible tick.
    fn poll(&mut self, now: Duration, work: &mut Work<'_, '_>) {
        if self.stale {
            if self.metrics.stop(self.id, work) {
                self.clear_readings();
            }
        } else if !self.data.rows.is_empty() || self.metrics.active() {
            self.inventory_dirty |= self.metrics.tick(self.id, now, &mut self.data, work);
        }
        self.poll_status(now, work);
    }

    fn clear_readings(&mut self) {
        for row in &mut self.data.rows {
            row.usage = None;
            row.pid = None;
            row.sample_at = None;
        }
        self.inventory_dirty = true;
    }

    fn poll_status(&mut self, now: Duration, work: &mut Work<'_, '_>) {
        if matches!(self.phase, Phase::Idle)
            && self.asked.is_none()
            && (work.take_service_refresh_request() || now >= self.due)
        {
            self.phase = Phase::Reading;
            work.start(
                self.id,
                WorkKind::Refresh,
                "dashboard service status",
                collect::status,
            );
        }
    }

    /// Whether the services shown are those last observed, and nothing is under way.
    fn settled(&self) -> bool {
        !self.stale && matches!(self.phase, Phase::Idle) && !self.due.is_zero()
    }

    /// Shows `progress` while a worker acts on the services `acted` picks. Only a fresh status can admit them for
    /// sampling again, even if their handles survive.
    fn act(&mut self, progress: String, acted: impl Fn(&Row) -> bool, work: &mut Work<'_, '_>) {
        self.phase = Phase::Acting(progress);
        if let Some(detail) = &mut self.detail {
            detail.stop(self.id, work);
        }
        for row in self.data.rows.iter_mut().filter(|row| acted(row)) {
            row.sampling_suspended = true;
            row.usage = None;
            row.sample_at = None;
            row.pid = None;
        }
        self.metrics.reconcile(self.id, &self.data, work);
        self.rebuild();
    }

    /// Says in the page why a key did nothing, unless an action is under way there.
    fn warn(&mut self, now: Duration, why: &str) {
        if !matches!(self.phase, Phase::Acting(_)) {
            self.feedback = Some((
                now + Duration::from_secs(2),
                Line::styled(format!(" {why}"), Style::new().fg(Color::Yellow)),
            ));
        }
    }

    /// What `change` is to do to every service of the selected one's environment, or why it cannot.
    fn whole(
        &self,
        change: Change,
        session: &Session<'_>,
        work: &Work<'_, '_>,
    ) -> Result<whole::Whole, String> {
        if session.busy(work) {
            return Err(BUSY.to_owned());
        }
        if !self.settled() || session.clock.monotonic() >= self.due {
            return Err("Service status is being read; try again".to_owned());
        }
        let row = self
            .selected()
            .ok_or_else(|| "Select a service of an environment".to_owned())?;
        whole::Whole::new(&self.data, &row.scope, change)
    }

    fn start_all(&mut self, session: &Session<'_>, work: &mut Work<'_, '_>) {
        match self.whole(Change::Start, session, work) {
            Ok(whole) => self.change_all(whole, work),
            Err(why) => self.warn(session.clock.monotonic(), &why),
        }
    }

    /// Asks before the services are stopped, once they could be.
    fn ask_to_stop_all(&mut self, session: &Session<'_>, work: &Work<'_, '_>) {
        match self.whole(Change::Stop, session, work) {
            Ok(whole) => self.asked = Some(whole),
            Err(why) => self.warn(session.clock.monotonic(), &why),
        }
    }

    /// Takes the answer to the question: `y` stops the services, and any other key leaves them.
    fn answer(
        &mut self,
        whole: whole::Whole,
        key: Key,
        session: &Session<'_>,
        work: &mut Work<'_, '_>,
    ) {
        let now = session.clock.monotonic();
        if key.code != KeyCode::Char('y') || key.modifiers != Modifiers::default() {
            self.warn(
                now,
                &format!("The services of {} were left alone", whole.scope()),
            );
        } else if session.busy(work) {
            self.warn(now, BUSY);
        } else {
            self.change_all(whole, work);
        }
    }

    fn change_all(&mut self, whole: whole::Whole, work: &mut Work<'_, '_>) {
        let scope = whole.scope().to_owned();
        let progress = whole.begin(self.id, work);
        self.act(progress, |row| row.scope == scope, work);
    }

    fn action(&self) -> Option<actions::Action> {
        if !self.settled() {
            return None;
        }
        actions::Action::available(&self.data, self.selected()?)
    }
}

impl Screen for Services {
    fn id(&self) -> u64 {
        self.id
    }
    fn kind(&self) -> ScreenKind {
        ScreenKind::Services
    }

    fn needs_redraw(&mut self, last: Duration, now: Duration) -> bool {
        let expired = self
            .feedback
            .as_ref()
            .is_some_and(|(until, _)| now >= *until);
        if expired {
            self.feedback = None;
        }
        let changed = match &mut self.detail {
            Some(detail) => !self.stale && detail.changed(&self.data, &self.metrics, last, now),
            None => std::mem::take(&mut self.table_changed),
        };
        changed || (expired && !matches!(self.phase, Phase::Acting(_)))
    }

    fn refresh_countdown(&self, now: Duration) -> Option<Line<'static>> {
        if !matches!(self.phase, Phase::Idle) || now >= self.due {
            return Some(Line::default());
        }
        let seconds = self.due.saturating_sub(now).as_secs_f64().ceil() as u64;
        Some(Line::styled(
            format!("{seconds}s"),
            Style::new().add_modifier(Modifier::DIM),
        ))
    }

    fn render(&mut self, frame: &mut Frame<'_>, session: &Session<'_>) {
        let area = session.content(frame, self.kind());
        // Match the Agent Matrix: up to 160 content cells plus the left rail.
        let width = (area.width.saturating_sub(3).min(160) + 1).min(area.width);
        let area = Rect {
            x: area.x + (area.width - width) / 2,
            width,
            ..area
        };
        if area.is_empty() {
            return;
        }
        let now = session.clock.monotonic();
        let question = self.asked.as_ref().map(|whole| {
            Line::styled(
                format!(
                    " Stop every service of {}? Press y to stop them",
                    clean(whole.scope())
                ),
                Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            )
        });
        let feedback = match &self.phase {
            Phase::Acting(text) => Some(Line::styled(text.clone(), PALETTE.accent())),
            _ => self
                .feedback
                .as_ref()
                .filter(|(until, _)| now < *until)
                .map(|(_, line)| line.clone()),
        };
        let feedback = question.or(feedback);
        if let Some(detail) = &mut self.detail {
            detail.draw(
                frame,
                area,
                session,
                (!self.stale).then_some(&self.data),
                &self.metrics,
                feedback,
            );
            return;
        }
        let legend = legend();
        let legend_height =
            super::widgets::wrapped_height(&legend, area.width, area.height.saturating_sub(3));
        let [area, legend_area] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(legend_height)]).areas(area);
        frame.render_widget(
            Paragraph::new(legend)
                .alignment(Alignment::Center)
                .wrap(Wrap { trim: false }),
            legend_area,
        );
        let rows = &self.data.rows;
        let warning = self.data.warning.as_ref().map(|warning| {
            Line::styled(
                format!(" {}", clean(warning)),
                Style::new().fg(Color::Yellow),
            )
        });
        if rows.is_empty() {
            let message = feedback.or(warning).unwrap_or_else(|| {
                let text = if !self.data.problems.is_empty() {
                    "Service status unavailable"
                } else if matches!(self.phase, Phase::Reading) {
                    "Reading service status…"
                } else {
                    "No services configured"
                };
                Line::styled(text, PALETTE.columns()).centered()
            });
            let height = if area.height >= 5 {
                3
            } else {
                u16::from(area.height > 1)
            };
            let [label, body] =
                Layout::vertical([Constraint::Length(height), Constraint::Min(0)]).areas(area);
            frame.render_widget(
                super::widgets::heading("Services", None, true),
                label.inner(Margin::new(0, height / 2)),
            );
            let inner = super::widgets::content_rail(frame, body, true);
            frame.render_widget(message, inner);
            return;
        }
        let message = warning.filter(|_| self.data.problems.is_empty());
        let lines: Vec<_> = if area.height < 8 {
            feedback.or(message).into_iter().collect()
        } else {
            feedback.into_iter().chain(message).collect()
        };
        let notes = u16::from(area.height >= 5 && !lines.is_empty())
            + u16::from(area.height >= 8 && lines.len() == 2);
        let [body, info] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(notes)]).areas(area);
        let height = if body.height >= 13 {
            3
        } else {
            u16::from(body.height >= 4)
        };
        let top = self.sections[0]
            .height()
            .saturating_add(height)
            .min(body.height.saturating_sub(height + 2).max(body.height / 2));
        let [workspace, features] =
            Layout::vertical([Constraint::Length(top), Constraint::Min(0)]).areas(body);
        self.sections[0].draw(frame, workspace, self.focus == 0, height);
        self.sections[1].draw(frame, features, self.focus == 1, height);

        frame.render_widget(Paragraph::new(lines), info);
    }

    fn on_done(
        &mut self,
        done: Done,
        session: &mut Session<'_>,
        work: &mut Work<'_, '_>,
    ) -> Transition {
        match done.outcome {
            Outcome::Services(Update::Status(data)) => {
                self.phase = Phase::Idle;
                self.due = session.clock.monotonic() + INTERVAL;
                session.badges = badges::Badges::from_snapshot(&data);
                self.replace(data, session);
                if let Some(detail) = &mut self.detail {
                    detail.reconcile(self.id, &self.data, self.stale, work);
                }
                self.metrics.changed();
            }
            Outcome::Services(Update::Action(result)) => {
                self.phase = Phase::Idle;
                self.feedback =
                    Some((session.clock.monotonic() + INTERVAL, result.report(session)));
                self.due = Duration::ZERO;
            }
            Outcome::Services(Update::ObserverEnded) => return Transition::Stay,
            other => other.dropped(session),
        }
        self.rebuild();
        Transition::Stay
    }

    fn hidden(&mut self, now: Duration, work: &mut Work<'_, '_>) {
        if let Some(detail) = &mut self.detail {
            detail.stop(self.id, work);
        }
        self.poll(now, work);
    }

    fn on_tick(
        &mut self,
        now: Duration,
        _: &mut Session<'_>,
        work: &mut Work<'_, '_>,
    ) -> Transition {
        self.poll(now, work);
        if self.inventory_dirty && self.detail.is_none() {
            self.table_changed = true;
            self.rebuild();
        }
        if !self.stale
            && !self.due.is_zero()
            && !matches!(self.phase, Phase::Acting(_))
            && let Some(detail) = &mut self.detail
        {
            detail.tick(self.id, &self.data, work);
        }
        Transition::Stay
    }

    fn focus_identity(&self) -> FocusIdentity {
        match self.selected() {
            Some(row) if row.scope != WORKSPACE_SCOPE => FocusIdentity::Environment {
                environment: row.scope.clone(),
            },
            _ => FocusIdentity::None,
        }
    }

    /// No plugin action applies to a service.
    fn focus_scopes(&self) -> Vec<Scope> {
        Vec::new()
    }

    fn subject(&self) -> Option<Subject> {
        let row = self.selected()?;
        let root = &self.data.root;
        let place = if row.scope == WORKSPACE_SCOPE {
            Subject {
                location: Location::At(root.clone()),
                environment: None,
                checkout: None,
                service: None,
            }
        } else {
            Subject::environment(root, &row.scope)
        };
        Some(Subject {
            service: Some(Served {
                name: row.status.name.clone(),
                port: row.status.ports.first().copied(),
                log: self.detail.as_ref().map(detail::Detail::shown_log),
            }),
            ..place
        })
    }

    fn reveal_environment(&mut self, name: &str, work: &mut Work<'_, '_>) -> Result<(), String> {
        self.reveal(name, work)
    }

    fn on_action(
        &mut self,
        action: ActionId,
        session: &mut Session<'_>,
        work: &mut Work<'_, '_>,
    ) -> Transition {
        if action.0 == "services.start_all" {
            self.start_all(session, work);
        } else if action.0 == "services.stop_all" {
            self.ask_to_stop_all(session, work);
        } else if let Some((stop, step)) = action.jump()
            && let Err(why) = self.jump(stop, step, work)
        {
            session.refuse(why);
        }
        Transition::Stay
    }

    fn handles(&self, action: ActionId) -> bool {
        action.jump().is_some() || matches!(action.0, "services.start_all" | "services.stop_all")
    }

    fn takes(&self, key: Key) -> bool {
        if key.modifiers == Modifiers::default() {
            match key.code {
                KeyCode::Enter => return self.detail.is_none(),
                KeyCode::Esc | KeyCode::Char('f') => return self.detail.is_some(),
                _ => {}
            }
        }
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        let shift = Modifiers {
            shift: true,
            ..Modifiers::default()
        };
        (key.modifiers == ctrl && matches!(key.code, KeyCode::Char('j' | 'k')))
            || (key.modifiers == shift && matches!(key.code, KeyCode::Char('R') | KeyCode::BackTab))
            || key.modifiers == Modifiers::default()
                && matches!(
                    key.code,
                    KeyCode::Char('q' | 'r' | 'j' | 'k' | 'u' | 'd' | 'R')
                        | KeyCode::Up
                        | KeyCode::Down
                        | KeyCode::Tab
                        | KeyCode::BackTab
                        | KeyCode::PageUp
                        | KeyCode::PageDown
                        | KeyCode::Home
                        | KeyCode::End
                        | KeyCode::Left
                        | KeyCode::Right
                )
    }

    fn on_key(
        &mut self,
        key: Key,
        session: &mut Session<'_>,
        work: &mut Work<'_, '_>,
    ) -> Option<Transition> {
        if let Some(asked) = self.asked.take() {
            self.answer(asked, key, session, work);
            return Some(Transition::Stay);
        }
        if !self.takes(key) {
            return None;
        }
        match key.code {
            KeyCode::Char('q') if self.detail.is_none() => return Some(Transition::Quit),
            KeyCode::Char('r') => self.due = Duration::ZERO,
            KeyCode::Enter => {
                if let Some(row) = self.selected() {
                    self.detail = Some(detail::Detail::new(&self.data, row));
                }
            }
            KeyCode::Esc | KeyCode::Char('q') => {
                if let Some(mut detail) = self.detail.take() {
                    detail.stop(self.id, work);
                }
                self.rebuild();
            }
            code if self.detail.is_some() && !matches!(code, KeyCode::Char('u' | 'R' | 'd')) => {
                if let Some(detail) = &mut self.detail {
                    detail.navigate(code);
                }
            }
            KeyCode::Tab | KeyCode::BackTab => self.switch(),
            KeyCode::Char('j' | 'k') if key.modifiers.ctrl => self.switch(),
            KeyCode::Char(key @ ('u' | 'R' | 'd')) => {
                let now = session.clock.monotonic();
                let action = match key {
                    'd' => actions::Action::Stop,
                    'R' => actions::Action::Restart,
                    _ => actions::Action::Start,
                };
                let busy = session.busy(work);
                if self.action().is_some_and(|a| a.permits(action))
                    && now < self.due
                    && !busy
                    && let Some(row) = self.selected()
                {
                    let progress = action.start(self.id, &self.data, row, work);
                    let address = inventory::Address::of(row);
                    self.act(progress, |row| address.matches(row), work);
                } else if busy {
                    self.warn(now, BUSY);
                } else {
                    let label = action.label();
                    self.warn(
                        now,
                        &format!("{label} unavailable · check service state and selection"),
                    );
                }
            }
            code => {
                if self.sections[self.focus].navigate(code) {
                    self.switch();
                }
            }
        }
        Some(Transition::Stay)
    }

    fn asks(&self) -> bool {
        self.asked.is_some()
    }

    fn own_footer(&self) -> Vec<(Key, String, &'static str)> {
        let plain = |code| Key {
            code,
            modifiers: Modifiers::default(),
        };
        if self.asks() {
            return vec![
                (plain(KeyCode::Char('y')), "y".into(), "Stop them"),
                (plain(KeyCode::Esc), "any other key".into(), "Leave them"),
            ];
        }
        let mut entries = if self.detail.is_some() {
            vec![
                (plain(KeyCode::Esc), "Esc/q".into(), "Back"),
                (plain(KeyCode::Char('j')), "j/k".into(), "Scroll"),
                (plain(KeyCode::Char('f')), "f".into(), "Follow"),
            ]
        } else {
            vec![
                (plain(KeyCode::Tab), "Tab".into(), "Focus"),
                (plain(KeyCode::Char('j')), "j/k".into(), "Select"),
                (plain(KeyCode::Enter), "Enter".into(), "Details"),
            ]
        };
        for action in [
            actions::Action::Start,
            actions::Action::Stop,
            actions::Action::Restart,
        ] {
            entries.push((
                plain(KeyCode::Char(action.key())),
                action.key().to_string(),
                action.label(),
            ));
        }
        entries.push((plain(KeyCode::Char('r')), "r".into(), "Refresh"));
        if self.detail.is_none() {
            entries.push((plain(KeyCode::Char('q')), "q".into(), "Quit"));
        }
        entries
    }
}
