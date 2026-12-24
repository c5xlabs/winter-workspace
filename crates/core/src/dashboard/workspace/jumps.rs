//! Where the overview's cursor is, whatever the layout: moving it straight to a repository with changes or to a named
//! environment, and what a copy takes from there.

use super::{Focus, WorkspaceScreen, env_cell};
use crate::config_model::DashboardLayout;
use crate::dashboard::collect::{Overview, Read};
use crate::dashboard::copy::{Checkout, Location, Subject};
use crate::dashboard::keys::{Step, Stop};
use crate::status::Probed;
use crate::workspace_files::PROJECTS_DIR;

/// Where the cursor is, in the order a jump visits: the table's rows, then each environment's repositories,
/// whatever the layout draws as rows. The label of an environment comes before its repositories, and a label
/// that names no environment before the first of them.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Place {
    Row(usize),
    Grid {
        environment: Option<usize>,
        repository: Option<usize>,
    },
}

/// Whether a worktree has uncommitted files or commits its main branch lacks.
pub(in crate::dashboard) fn changed(read: &Read<Probed>) -> bool {
    matches!(read, Read::Ok(probed) if probed.row.dirty > 0 || probed.row.ahead > 0)
}

impl WorkspaceScreen {
    fn place(&self, o: &Overview) -> Place {
        if self.focus == Focus::Table {
            return Place::Row(self.table_cursor);
        }
        let (row, col) = self.grid_cursor;
        let (environment, repository) = match self.layout(o) {
            DashboardLayout::ReposAsRows => (col.checked_sub(1), Some(row)),
            DashboardLayout::ReposAsColumns => (Some(row), col.checked_sub(1)),
            DashboardLayout::List if !o.projects.is_empty() => {
                (Some(row / o.projects.len()), Some(row % o.projects.len()))
            }
            DashboardLayout::List | DashboardLayout::Auto => (None, None),
        };
        Place::Grid {
            environment,
            repository,
        }
    }

    /// What the cursor names for a copy. The label of a repository is its source checkout.
    pub(super) fn copied(&self) -> Option<Subject> {
        let o = self.overview()?;
        let root = &o.workspace.root;
        Some(match self.place(o) {
            Place::Row(row) => {
                let row = o.table.get(row)?;
                let location = Location::Listed {
                    kind: row.kind,
                    name: row.name.clone(),
                };
                let branch = match &row.state {
                    Read::Ok(read) => Read::Ok(read.branch.clone()),
                    Read::Absent => Read::Absent,
                    Read::Unreadable => Read::Unreadable,
                };
                Subject::checkout(
                    location,
                    Checkout {
                        name: row.name.clone(),
                        branch,
                    },
                )
            }
            Place::Grid {
                environment,
                repository,
            } => {
                let environment = environment.and_then(|i| o.environments.get(i));
                let project = repository.and_then(|i| Some((i, o.projects.get(i)?)));
                match (environment, project) {
                    (Some(env), Some((i, project))) => Subject::worktree(
                        root,
                        &env.name,
                        Checkout::probed(&project.name, env_cell(env, i)),
                    ),
                    (Some(env), None) => Subject::environment(root, &env.name),
                    (None, Some((_, project))) => Subject::checkout(
                        Location::At(root.join(PROJECTS_DIR).join(&project.name)),
                        Checkout::probed(&project.name, &project.source),
                    ),
                    (None, None) => return None,
                }
            }
        })
    }

    /// Puts the cursor on `environment`, on `repository` of it when one is given and otherwise on what the
    /// cursor's repository is there.
    fn go(&mut self, environment: usize, repository: Option<usize>) {
        let Some(o) = self.overview() else {
            return;
        };
        let (row, col) = self.grid_cursor;
        let cursor = match (self.layout(o), o.projects.len()) {
            (DashboardLayout::ReposAsRows, _) => (repository.unwrap_or(row), environment + 1),
            (DashboardLayout::ReposAsColumns, _) => {
                (environment, repository.map_or(col, |i| i + 1))
            }
            (DashboardLayout::List, projects) if projects > 0 => (
                environment * projects + repository.unwrap_or(row % projects),
                col,
            ),
            (DashboardLayout::List | DashboardLayout::Auto, _) => return,
        };
        self.focus = Focus::Grid;
        self.grid_cursor = cursor;
        self.clamp();
    }

    /// Moves the cursor to the next `stop`, or answers that there is none.
    pub(super) fn jump(&mut self, stop: Stop, step: Step) -> Result<(), String> {
        let Some(o) = self.overview() else {
            return Err("The workspace is still being read".to_owned());
        };
        let from = self.place(o);
        let to = match stop {
            Stop::Change => {
                let rows = o.table.iter().enumerate().filter_map(|(i, row)| {
                    matches!(&row.state, Read::Ok(read) if read.dirty > 0 || read.ahead > 0)
                        .then_some(Place::Row(i))
                });
                let cells = o.environments.iter().enumerate().flat_map(|(i, env)| {
                    (0..o.projects.len())
                        .filter(|&repository| changed(env_cell(env, repository)))
                        .map(move |repository| Place::Grid {
                            environment: Some(i),
                            repository: Some(repository),
                        })
                });
                step.from(&from, rows.chain(cells))
            }
            Stop::Failure => None,
        };
        match to {
            Some(Place::Row(row)) => {
                self.focus = Focus::Table;
                self.table_cursor = row;
            }
            Some(Place::Grid {
                environment: Some(environment),
                repository,
            }) => self.go(environment, repository),
            _ => return Err(stop.none(step)),
        }
        Ok(())
    }

    /// Puts the cursor on the environment `name`, unless it is there already.
    pub(super) fn reveal(&mut self, name: &str) -> Result<(), String> {
        let Some(o) = self.overview() else {
            return Err("The workspace is still being read".to_owned());
        };
        let Some(index) = o.environments.iter().position(|env| env.name == name) else {
            return Err(format!("The workspace shows no environment {name}"));
        };
        let there =
            matches!(self.place(o), Place::Grid { environment, .. } if environment == Some(index));
        if !there {
            self.go(index, None);
        }
        Ok(())
    }
}
