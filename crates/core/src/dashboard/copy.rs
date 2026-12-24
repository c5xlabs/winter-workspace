//! Copying what has the focus: which text each thing on a screen offers, and the notice that says what became of it.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::clipboard::{self, Taken};
use super::collect::{self, Read};
use super::detail::TableTarget;
use super::keys::ActionId;
use super::work::{Outcome, SESSION, WorkKind, WorkerPorts};
use super::{Dashboard, Notice, Session, Severity};
use crate::config_load;
use crate::git;
use crate::status::Probed;
use crate::trace::roots;

/// How long the word on a copy stays.
const LASTS: Duration = Duration::from_secs(4);

/// What a copy key asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Path,
    Branch,
    Commit,
    Environment,
    RepositoryAddress,
    ServiceAddress,
    Log,
}

impl What {
    pub(crate) fn of(action: ActionId) -> Option<Self> {
        Some(match action.0 {
            "copy.path" => Self::Path,
            "copy.branch" => Self::Branch,
            "copy.commit" => Self::Commit,
            "copy.environment" => Self::Environment,
            "copy.repository_address" => Self::RepositoryAddress,
            "copy.service_address" => Self::ServiceAddress,
            "copy.log" => Self::Log,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Path => "path",
            Self::Branch => "branch name",
            Self::Commit => "commit id",
            Self::Environment => "environment name",
            Self::RepositoryAddress => "repository address",
            Self::ServiceAddress => "service address",
            Self::Log => "visible log lines",
        }
    }
}

/// Where a checkout or an environment is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Location {
    At(PathBuf),
    /// The row of the workspace table, whose place the configuration gives.
    Listed {
        kind: TableTarget,
        name: String,
    },
}

/// A checkout with the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Checkout {
    pub name: String,
    /// The branch its last read gave, `None` when `HEAD` is detached.
    pub branch: Read<Option<String>>,
}

impl Checkout {
    pub(crate) fn probed(name: &str, read: &Read<Probed>) -> Self {
        Self {
            name: name.to_owned(),
            branch: match read {
                Read::Ok(probed) => Read::Ok(probed.row.branch.clone()),
                Read::Absent => Read::Absent,
                Read::Unreadable => Read::Unreadable,
            },
        }
    }
}

/// A service with the focus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Served {
    pub name: String,
    pub port: Option<u16>,
    /// The log lines on the screen; `None` where no log is open.
    pub log: Option<Vec<String>>,
}

/// What the focus of a screen names, as far as it can be copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Subject {
    pub location: Location,
    pub environment: Option<String>,
    pub checkout: Option<Checkout>,
    pub service: Option<Served>,
}

impl Subject {
    pub(crate) fn environment(root: &Path, name: &str) -> Self {
        Self {
            location: Location::At(root.join(name)),
            environment: Some(name.to_owned()),
            checkout: None,
            service: None,
        }
    }

    pub(crate) fn checkout(location: Location, checkout: Checkout) -> Self {
        Self {
            location,
            environment: None,
            checkout: Some(checkout),
            service: None,
        }
    }

    pub(crate) fn worktree(root: &Path, environment: &str, checkout: Checkout) -> Self {
        Self {
            location: Location::At(root.join(environment).join(&checkout.name)),
            environment: Some(environment.to_owned()),
            checkout: Some(checkout),
            service: None,
        }
    }
}

/// The text to copy, or how a worker reads it.
#[derive(Debug, PartialEq, Eq)]
enum Source {
    Text(String),
    Path(Location),
    Commit { name: String, location: Location },
    Address { name: String, location: Location },
}

impl Source {
    /// What `what` is of `subject`, or why there is none.
    fn of(what: What, subject: Subject) -> Result<Self, String> {
        let Subject {
            location,
            environment,
            checkout,
            service,
        } = subject;
        let checkout = || {
            let checkout = checkout.ok_or_else(|| "Select a repository to copy that".to_owned())?;
            match checkout.branch {
                Read::Absent => Err(format!("{} is not checked out here", checkout.name)),
                _ => Ok(checkout),
            }
        };
        let service = || service.ok_or_else(|| "Select a service to copy that".to_owned());
        Ok(match what {
            What::Path => Self::Path(location),
            What::Branch => {
                let checkout = checkout()?;
                match checkout.branch {
                    Read::Ok(Some(branch)) => Self::Text(branch),
                    Read::Ok(None) => return Err(format!("{} is on no branch", checkout.name)),
                    Read::Absent | Read::Unreadable => {
                        return Err(format!("{} could not be read", checkout.name));
                    }
                }
            }
            What::Commit => Self::Commit {
                name: checkout()?.name,
                location,
            },
            What::RepositoryAddress => Self::Address {
                name: checkout()?.name,
                location,
            },
            What::Environment => Self::Text(
                environment.ok_or_else(|| "Select an environment to copy its name".to_owned())?,
            ),
            What::ServiceAddress => {
                let service = service()?;
                let port = service
                    .port
                    .ok_or_else(|| format!("No port of {} is known", service.name))?;
                Self::Text(format!("http://localhost:{port}"))
            }
            What::Log => {
                let lines = service()?
                    .log
                    .ok_or_else(|| "Open a service's log to copy its lines".to_owned())?;
                if lines.is_empty() {
                    return Err("The log shows no lines".to_owned());
                }
                Self::Text(lines.join("\n") + "\n")
            }
        })
    }

    fn read(self, ports: &WorkerPorts<'_>) -> Result<String, String> {
        let text = |path: PathBuf| {
            path.into_os_string()
                .into_string()
                .map_err(|_| "The path is no text that can be copied".to_owned())
        };
        match self {
            Self::Text(text) => Ok(text),
            Self::Path(location) => text(location.resolve(ports)?),
            Self::Commit { name, location } => {
                let path = location.resolve(ports)?;
                git::head(ports.programs, ports.tracer, &name, &path)
                    .map_err(|_| format!("The latest commit of {name} could not be read"))
            }
            Self::Address { name, location } => {
                let path = location.resolve(ports)?;
                let origin = git::origin_url(ports.programs, ports.tracer, &name, &path)
                    .map_err(|_| format!("The origin of {name} could not be read"))?
                    .ok_or_else(|| format!("{name} has no origin"))?;
                web_address(&origin.to_string_lossy())
                    .ok_or_else(|| format!("The origin of {name} has no web address"))
            }
        }
    }
}

impl Location {
    fn resolve(self, ports: &WorkerPorts<'_>) -> Result<PathBuf, String> {
        match self {
            Self::At(path) => Ok(path),
            Self::Listed { kind, name } => config_load::load(ports.files, ports.start)
                .ok()
                .and_then(|workspace| {
                    collect::table_targets(ports.files, &workspace)
                        .into_iter()
                        .find(|target| target.kind == kind && target.name == name)
                })
                .map(|target| target.path)
                .ok_or_else(|| format!("{name} is no longer configured")),
        }
    }
}

/// The page of the repository that `origin` names, on the web server of the same host: what a browser opens. A
/// user name and a password in `origin` are left out. `None` when it names no host.
fn web_address(origin: &str) -> Option<String> {
    let origin = origin.trim();
    let (scheme, authority, path) = match origin.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = rest.split_once('/')?;
            let scheme = scheme.to_ascii_lowercase();
            (scheme, authority, path)
        }
        // `user@host:path`, where nothing before the colon holds a slash.
        None => {
            let (authority, path) = origin.split_once(':')?;
            if authority.contains('/') {
                return None;
            }
            ("ssh".to_owned(), authority, path)
        }
    };
    let host = authority.rsplit('@').next()?;
    let (scheme, host) = match scheme.as_str() {
        "http" | "https" => (scheme.as_str(), host),
        // The port is that of the other protocol.
        "ssh" | "git" | "git+ssh" | "ssh+git" => {
            let end = if host.starts_with('[') {
                host.find(']')? + 1
            } else {
                host.find(':').unwrap_or(host.len())
            };
            ("https", &host[..end])
        }
        _ => return None,
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    (!host.is_empty() && !path.is_empty()).then(|| format!("{scheme}://{host}/{path}"))
}

/// How one copy went.
pub(crate) struct Copied {
    what: What,
    /// The text, and who took it.
    result: Result<(String, Taken), String>,
}

impl Dashboard<'_, '_, '_> {
    /// Starts copying `what` of the focus of the active screen, or answers why there is nothing to copy.
    pub(super) fn copy(&mut self, what: What) -> Result<(), String> {
        let subject = self.stack[self.active]
            .subject()
            .ok_or_else(|| "Nothing is selected to copy".to_owned())?;
        let source = Source::of(what, subject)?;
        self.work
            .start(SESSION, WorkKind::Copy, roots::COPY, move |ports, _| {
                let result = source.read(ports).map(|text| {
                    let taken = clipboard::offer(ports, &text);
                    (text, taken)
                });
                Outcome::Copied(Copied { what, result })
            });
        Ok(())
    }
}

/// Says how a copy went, and answers the text the terminal is still to be handed.
pub(super) fn finish(copied: Copied, session: &mut Session<'_>) -> Option<String> {
    let (text, taken) = match copied.result {
        Ok(result) => result,
        Err(why) => {
            session.refuse(why);
            return None;
        }
    };
    let what = copied.what.name();
    let mut said = match taken {
        Taken::Clipboard => format!("Copied the {what}"),
        // Neither tmux nor a terminal answers whether the clipboard took it.
        Taken::Tmux => format!("Sent the {what} to tmux and the terminal's clipboard"),
        Taken::Nobody => format!("Sent the {what} to the terminal's clipboard"),
    };
    if copied.what != What::Log {
        said = format!("{said}\n{text}");
    }
    let notice = Notice {
        hidden_on: None,
        severity: Severity::Information,
        title: None,
        text: said,
        batch: None,
    };
    session.renew(notice, LASTS);
    (taken == Taken::Nobody).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_of_any_protocol_becomes_the_page_of_its_host() {
        for (origin, page) in [
            (
                "git@example.test:team/api.git",
                Some("https://example.test/team/api"),
            ),
            (
                "example.test:team/api",
                Some("https://example.test/team/api"),
            ),
            (
                "ssh://git@example.test:2222/team/api.git",
                Some("https://example.test/team/api"),
            ),
            (
                "ssh://git@[2001:db8::1]:22/api",
                Some("https://[2001:db8::1]/api"),
            ),
            (
                "git://example.test/api.git/",
                Some("https://example.test/api"),
            ),
            (
                "https://example.test:8443/team/api.git",
                Some("https://example.test:8443/team/api"),
            ),
            (
                "http://example.test/a/b/c",
                Some("http://example.test/a/b/c"),
            ),
            // Credentials never reach the clipboard.
            (
                "https://user:secret@example.test/api.git",
                Some("https://example.test/api"),
            ),
            (
                "https://user:se@cret@example.test/api",
                Some("https://example.test/api"),
            ),
            ("/srv/git/api.git", None),
            ("../api", None),
            ("file:///srv/git/api.git", None),
            ("./odd:name", None),
            ("https://example.test/", None),
            ("", None),
        ] {
            assert_eq!(web_address(origin).as_deref(), page, "{origin}");
        }
    }

    fn worktree(branch: Read<Option<String>>) -> Subject {
        Subject::worktree(
            Path::new("/ws"),
            "alpha",
            Checkout {
                name: "api".into(),
                branch,
            },
        )
    }

    #[test]
    fn each_thing_of_a_worktree_is_offered_and_the_rest_says_why_not() {
        let topic = || worktree(Read::Ok(Some("topic".into())));
        let at = || Location::At("/ws/alpha/api".into());
        let of = |what| Source::of(what, topic());
        assert_eq!(of(What::Path), Ok(Source::Path(at())));
        assert_eq!(of(What::Branch), Ok(Source::Text("topic".into())));
        assert_eq!(of(What::Environment), Ok(Source::Text("alpha".into())));
        assert_eq!(
            of(What::Commit),
            Ok(Source::Commit {
                name: "api".into(),
                location: at()
            })
        );
        assert_eq!(
            of(What::ServiceAddress),
            Err("Select a service to copy that".into())
        );
        for (branch, why) in [
            (Read::Ok(None), "api is on no branch"),
            (Read::Unreadable, "api could not be read"),
            (Read::Absent, "api is not checked out here"),
        ] {
            assert_eq!(Source::of(What::Branch, worktree(branch)), Err(why.into()));
        }
        assert_eq!(
            Source::of(
                What::Commit,
                Subject::environment(Path::new("/ws"), "alpha")
            ),
            Err("Select a repository to copy that".into())
        );
    }

    #[test]
    fn a_service_offers_its_address_and_the_lines_shown() {
        let served = |port, log: Option<&[&str]>| Subject {
            service: Some(Served {
                name: "web".into(),
                port,
                log: log.map(|lines| lines.iter().map(|&line| line.into()).collect()),
            }),
            ..Subject::environment(Path::new("/ws"), "alpha")
        };
        let of = |what, subject| match Source::of(what, subject) {
            Ok(Source::Text(text)) | Err(text) => text,
            Ok(other) => panic!("{other:?}"),
        };
        assert_eq!(
            of(What::ServiceAddress, served(Some(4080), None)),
            "http://localhost:4080"
        );
        assert_eq!(
            of(What::ServiceAddress, served(None, None)),
            "No port of web is known"
        );
        assert_eq!(
            of(What::Log, served(None, Some(&["one", "two"]))),
            "one\ntwo\n"
        );
        assert_eq!(
            of(What::Log, served(None, Some(&[]))),
            "The log shows no lines"
        );
        assert_eq!(
            of(What::Log, served(None, None)),
            "Open a service's log to copy its lines"
        );
    }
}
