//! Moving the inventory's cursor straight to a failed service or to the services of a named environment.

use super::{Health, Row, Services, State, Work, detail};
use crate::dashboard::keys::{Step, Stop};

impl Row {
    /// Whether the service failed, as far as an observation tells: it cannot be observed, it runs and its health
    /// check fails, or its pane, process or container is there and its program has ended though it was to go on. A
    /// service that was never started, or was stopped, is not failed.
    fn failed(&self) -> bool {
        self.unavailable.is_some()
            || match self.status.state {
                State::Running => self.status.health == Health::Unhealthy,
                State::Stopped => {
                    self.status.handle.is_some() && !self.status.ends_by_design && !self.utility
                }
                State::Unknown => false,
            }
    }
}

impl Services {
    /// Selects the row at `index` of the inventory. An open detail becomes that service's.
    fn select(&mut self, index: usize, work: &mut Work<'_, '_>) {
        let open = self.detail.take();
        let reopen = open.is_some();
        if let Some(mut detail) = open {
            detail.stop(self.id, work);
        }
        self.rebuild();
        for section in 0..self.sections.len() {
            if self.sections[section].select(index) {
                self.focus = section;
            }
        }
        if reopen && let Some(row) = self.data.rows.get(index) {
            self.detail = Some(detail::Detail::new(&self.data, row));
        }
        self.table_changed = true;
    }

    /// Moves the cursor to the next `stop`, or answers that there is none.
    pub(super) fn jump(
        &mut self,
        stop: Stop,
        step: Step,
        work: &mut Work<'_, '_>,
    ) -> Result<(), String> {
        let to = self.next(stop, step).ok_or_else(|| stop.none(step))?;
        self.select(to, work);
        Ok(())
    }

    /// The inventory row of the next `stop` before or after the selected one.
    fn next(&self, stop: Stop, step: Step) -> Option<usize> {
        let rows = &self.data.rows;
        let selected = self.selected();
        let from = selected.and_then(|row| rows.iter().position(|held| std::ptr::eq(held, row)));
        match stop {
            Stop::Failure => step
                .from(
                    &from,
                    rows.iter()
                        .enumerate()
                        .filter(|(_, row)| row.failed())
                        .map(|(index, _)| Some(index)),
                )
                .flatten(),
            Stop::Change => None,
        }
    }

    /// Selects the first service of the environment `name`, unless one of its services is selected.
    pub(super) fn reveal(&mut self, name: &str, work: &mut Work<'_, '_>) -> Result<(), String> {
        if self.due.is_zero() && self.data.rows.is_empty() {
            return Err("Service status is still being read".to_owned());
        }
        if self.selected().is_some_and(|row| row.scope == name) {
            return Ok(());
        }
        let first = self
            .data
            .rows
            .iter()
            .position(|row| row.scope == name)
            .ok_or_else(|| format!("{name} has no services"))?;
        if let Some(mut detail) = self.detail.take() {
            detail.stop(self.id, work);
        }
        self.select(first, work);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::inventory::ClientRoute;
    use super::super::{Backend, Snapshot, WORKSPACE_SCOPE};
    use super::*;
    use crate::services::provider::ServiceStatus;

    fn row(scope: &str, name: &str, state: State, health: Health) -> Row {
        Row {
            scope: scope.into(),
            backend: Backend::Tmux,
            declared: true,
            foreign: false,
            utility: false,
            status: ServiceStatus {
                runtime_id: None,
                name: name.into(),
                ends_by_design: false,
                state,
                health,
                ports: Vec::new(),
                handle: None,
                log_path: None,
                since: None,
            },
            unavailable: None,
            session: None,
            client: ClientRoute::Invocation,
            sampling_suspended: false,
            usage: None,
            sample_at: None,
            pid: None,
            config: None,
        }
    }

    /// A workspace service, then two environments of two services; `alpha/web` and `beta/api` failed.
    fn services() -> Services {
        let up = |scope, name| row(scope, name, State::Running, Health::Healthy);
        let mut services = Services::new();
        services.data = Snapshot {
            rows: vec![
                up(WORKSPACE_SCOPE, "db"),
                up("alpha", "api"),
                row("alpha", "web", State::Running, Health::Unhealthy),
                row("beta", "api", State::Unknown, Health::Unknown),
                up("beta", "web"),
            ],
            ..Snapshot::default()
        };
        services.data.rows[3].unavailable = Some("no answer".into());
        services.rebuild();
        services
    }

    fn at(services: &mut Services, index: usize) -> &Services {
        for section in 0..2 {
            if services.sections[section].select(index) {
                services.focus = section;
            }
        }
        services
    }

    #[test]
    fn a_failure_jump_visits_the_failed_services_in_the_order_shown() {
        let services = &mut services();
        for (from, step, to) in [
            (0, Step::Next, Some(2)),
            (2, Step::Next, Some(3)),
            (3, Step::Next, None),
            (4, Step::Previous, Some(3)),
            (2, Step::Previous, None),
        ] {
            assert_eq!(
                at(services, from).next(Stop::Failure, step),
                to,
                "{from} {step:?}"
            );
        }
        assert_eq!(Services::new().next(Stop::Failure, Step::Next), None);
    }

    #[test]
    fn a_service_that_ended_failed_and_one_that_was_never_started_did_not() {
        let mut stopped = row("alpha", "api", State::Stopped, Health::Unhealthy);
        assert!(!stopped.failed());
        stopped.status.handle = Some("winter-alpha:0.0".into());
        assert!(stopped.failed());
        stopped.status.ends_by_design = true;
        assert!(!stopped.failed());
        assert!(!row("alpha", "api", State::Unknown, Health::Unknown).failed());
    }
}
