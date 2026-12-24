//! The architecture rules of the repository: which packages the workspace has and how they may depend on one
//! another, what a library source may name, what a command file may name, what the CI workflow and the Cargo aliases hold,
//! and what the contributor documents link to and tell a reader to run.
//!
//! Each rule is a function over inputs its caller passes in and answers the violations it finds; an empty answer
//! is a pass. Nothing here reads a file or starts a process: the integration test of this package gathers the
//! inputs from the checkout.

use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

use cargo_metadata::{DependencyKind, Metadata};

/// The composition root: the package of the binary.
pub const CLI: &str = "winter-workspace";
/// The library: parsing, commands, domain, and adapters.
pub const CORE: &str = "winter-workspace-core";
/// Test support for the other packages.
pub const TEST_SUPPORT: &str = "winter-workspace-test-support";
/// The development driver, which holds these rules.
pub const DEV: &str = "winter-workspace-dev";

/// The packages the workspace has.
const MEMBERS: [&str; 4] = [CLI, CORE, DEV, TEST_SUPPORT];

/// The edges workspace packages may have between them: from, to, kind.
const ALLOWED_EDGES: [(&str, &str, EdgeKind); 4] = [
    (CLI, CORE, EdgeKind::Normal),
    (CLI, TEST_SUPPORT, EdgeKind::Dev),
    (CORE, TEST_SUPPORT, EdgeKind::Dev),
    (DEV, TEST_SUPPORT, EdgeKind::Normal),
];

/// The packages that are never published.
const UNPUBLISHED: [&str; 4] = MEMBERS;

/// What no library source may name. The library returns values: streams, the process environment, and the exit
/// belong to the binary, and so does handing the terminal's foreground to a process group.
const FORBIDDEN_TOKENS: [&str; 17] = [
    "std::io::stdout",
    "std::io::stderr",
    "io::stdout(",
    "io::stderr(",
    "println!",
    "eprintln!",
    "print!",
    "eprint!",
    "dbg!",
    "std::process::exit",
    "process::exit(",
    "std::env::var",
    "std::env::vars",
    "std::env::args",
    "std::env::current_dir",
    "tcsetpgrp",
    "tcgetpgrp",
];

/// What no binary source may name: the start of a child, the wait on one, and a signal to one belong to the program
/// port of the library. A signal to the process itself is no such call.
const BINARY_SPAWN_TOKENS: [&str; 10] = [
    "process::Command",
    "libc::fork",
    "libc::posix_spawn",
    "libc::waitpid",
    "libc::waitid",
    "libc::kill",
    "libc::killpg",
    "rustix::process::kill",
    "rustix::process::wait",
    "rustix::runtime::fork",
];

/// The tokens each forbidden in every library source but the ones named beside it: the file system, the start of
/// a process, and the clock, the sleep, the random draw, and the operating-system calls that the program port
/// alone reads, waits on, and makes, the file port also making the calls that rename. The tests of the macOS
/// libproc adapter, in a file of their own, may use the file system, a process, the clock, and the sleep for their
/// real children and real tmux server; the adapter itself may not. The random draw is also
/// allowed in the skill projection, links and copies, for the suffix of a staging name.
const PORT_TOKENS: [(&str, &[&str]); 6] = [
    (
        "std::fs",
        &[
            "crates/core/src/files.rs",
            "crates/core/src/libproc/tests.rs",
        ],
    ),
    (
        "process::Command",
        &[
            "crates/core/src/programs.rs",
            "crates/core/src/libproc/tests.rs",
        ],
    ),
    (
        "Instant::now",
        &[
            "crates/core/src/programs.rs",
            "crates/core/src/libproc/tests.rs",
        ],
    ),
    (
        "thread::sleep",
        &[
            "crates/core/src/programs.rs",
            "crates/core/src/libproc/tests.rs",
        ],
    ),
    (
        "fastrand",
        &[
            "crates/core/src/programs.rs",
            "crates/core/src/harness/skills.rs",
        ],
    ),
    (
        "rustix",
        &["crates/core/src/programs.rs", "crates/core/src/files.rs"],
    ),
];

/// The directory of the command files, from the repository root.
const COMMAND_FILES: &str = "crates/core/src/commands/";

/// What no command file may name. A command file holds its arguments, one call into a domain module, and the
/// mapping of that call's outcome; these are the names of what such a call stands on.
///
/// A deny-list: the change that adds a module only a domain entry may call adds its name here.
const COMMAND_FILE_NAMES: [&str; 50] = [
    // The file port.
    "ReadFiles",
    "WriteFiles",
    "OsFiles",
    "ScratchFiles",
    "LogFiles",
    // The program port.
    "RunPrograms",
    "OsPrograms",
    // The provider interface and host port.
    "ServiceProvider",
    "ProviderHost",
    "services::provider",
    "services::host",
    // The modules a domain entry stands on.
    "workspace_root",
    "workspace_files",
    "config_file",
    "config_load",
    "config_lock",
    "config_merge",
    "config_model",
    "config_edit",
    "state_registry",
    "environments",
    "drift",
    "workspace_exclude",
    "git::",
    "checkout::",
    "env_selection",
    "worktree::",
    "nested::",
    "fan_out",
    "integration",
    "load_select",
    "scope_env::resolve",
    "scope_env::lookup",
    "provision::plan",
    "provision::execute",
    "provision::services",
    "provision::preview",
    "provision::teardown",
    "lint::ignore",
    "lint::scopes",
    "lint::builtin",
    "hooks::",
    "scripts::",
    // The file formats.
    "toml::",
    "toml_edit",
    // Writing, and how a failed write ends.
    "writeln!",
    "write!(",
    "to_writer",
    "InternalError",
    "Backtrace",
];

/// The library sources that the compiled topic map is read through, from the repository root. They hold no
/// file read and no environment access: the map is embedded and the topics are the same in every run.
const TOPIC_FILES: [&str; 2] = [
    "crates/core/src/topics.rs",
    "crates/core/src/commands/context.rs",
];

/// What a topic file names besides [`COMMAND_FILE_NAMES`].
const TOPIC_FILE_EXTRA_NAMES: [&str; 2] = ["std::fs", "std::env"];

/// The values of the workflow's `run:` lines, in order: the gate job, which needs no release tool, then the
/// notices job, which bootstraps the pinned renderer and checks the notices with it, then the pull-request job
/// that judges the range, then the dist job, which bootstraps the pinned distribution tool, plans the assets and
/// builds the native archive, and runs it, then the format job, which bootstraps the pinned formatter and checks with it.
const WORKFLOW_RUNS: [&str; 25] = [
    "rustup toolchain install",
    "cargo fetch --locked",
    "python3 scripts/check-cli.py --fetch",
    "cargo dev gate full",
    "cargo dev notes check",
    "rustup toolchain install",
    "cargo fetch --locked",
    "./scripts/bootstrap-tools.sh",
    "cargo dev notices check",
    "rustup toolchain install",
    "cargo fetch --locked",
    "cargo dev notes owed \"$BASE\" \"$HEAD\"",
    "rustup toolchain install",
    "sudo apt-get install --yes --no-install-recommends musl-tools",
    "cargo fetch --locked",
    "./scripts/bootstrap-tools.sh",
    "cargo dev dist check",
    "cargo dev dist build",
    "cargo dev dist smoke",
    "./scripts/bootstrap-tools.sh",
    ".tools/bin/dprint check",
    "brew install tmux",
    "rustup toolchain install",
    "cargo fetch --locked",
    "cargo test --locked -p winter-workspace-core --lib --test service_tmux_real_macos -- libproc services::tmux::versioned macos",
];

/// The values of the workflow's `uses:` lines, in order: the checkout action of each job, at a full commit id.
const WORKFLOW_USES: [&str; 6] = [
    "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
    "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
    "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
    "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
    "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
    "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
];

/// The aliases `.cargo/config.toml` defines.
const ALIASES: [&str; 2] = ["dev", "scenarios"];

/// The entry point of the contributor documents.
const ENTRY_POINT: &str = "AGENTS.md";

/// The directory of the context tree, with its separator.
const CONTEXT_TREE: &str = "context/";

/// The name of the document that routes to the others of its directory.
const INDEX: &str = "index.md";

/// The commands a contributor document may tell a reader to run, beside a `cargo test -p` call on a workspace
/// package. `cargo scenarios` also takes one filter, and `cargo dev bless` is named without its arguments.
const DOCUMENTED_COMMANDS: [&str; 17] = [
    "cargo dev gate slice",
    "cargo dev gate full",
    "cargo dev notes check",
    "cargo dev fmt",
    "cargo dev notices",
    "cargo dev notices check",
    "cargo dev dist check",
    "cargo dev dist build",
    "cargo dev dist smoke",
    "./scripts/bootstrap-tools.sh",
    ".tools/bin/dist generate",
    ".tools/bin/dprint fmt",
    ".tools/bin/dprint check",
    "cargo dev bless",
    "cargo scenarios",
    "cargo fetch --locked",
    "cargo update --workspace --offline",
];

/// The headings of the three parts of the verifiability matrix.
const COMMANDS_PART: &str = "Commands";
const MANUAL_PART: &str = "Manual testing";
const TOOLS_PART: &str = "Tools";

/// The kind of a dependency between two workspace packages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    Normal,
    Dev,
    Build,
    /// A kind Cargo reports that this module does not know. No rule allows it.
    Unknown,
}

impl fmt::Display for EdgeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Normal => "normal",
            Self::Dev => "dev",
            Self::Build => "build",
            Self::Unknown => "unknown",
        })
    }
}

/// A dependency of one workspace package on another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// The name of the package depended on.
    pub to: String,
    pub kind: EdgeKind,
}

/// A workspace package, as far as the rules read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub name: String,
    /// False when the manifest declares `publish = false`.
    pub publishable: bool,
    /// Its dependencies on workspace packages; third-party dependencies are not edges.
    pub edges: Vec<Edge>,
}

/// One breach of a rule, carrying the offender.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    /// The workspace has a package the layout does not list.
    UnlistedMember { package: String },
    /// The workspace lacks a package the layout lists.
    MissingMember { package: String },
    /// A workspace package depends on another in a way the layout does not list.
    UnlistedEdge {
        from: String,
        to: String,
        kind: EdgeKind,
    },
    /// A workspace package build-depends on another.
    BuildEdge { from: String, to: String },
    /// A package that is never published does not declare `publish = false`.
    Publishable { package: String },
    /// A library source names what the library may not name. `line` counts from 1.
    ForbiddenToken {
        file: String,
        line: usize,
        token: &'static str,
    },
    /// A topic source or a library or binary message names the program by its executable's name or its launcher
    /// form instead of the program token or the invoked name. `line` counts from 1.
    ProgramName { file: String, line: usize },
    /// A library or binary source writes the executable's name as a string literal outside the lines of
    /// [`EXECUTABLE_LITERALS`]. `line` counts from 1.
    ExecutableLiteral { file: String, line: usize },
    /// A topic source or a library or binary message names a workspace command as `winter <command>`, a command
    /// the `winter` launcher does not have. `line` counts from 1.
    LauncherCommand {
        file: String,
        line: usize,
        command: String,
    },
    /// A binary source names what only the program port may name. `line` counts from 1.
    BinarySpawnToken {
        file: String,
        line: usize,
        token: &'static str,
    },
    /// A command file names what only a domain module may name. `line` counts from 1.
    CommandFileName {
        file: String,
        line: usize,
        name: &'static str,
    },
    /// A topic file names what the embedded map never needs. `line` counts from 1.
    TopicFileName {
        file: String,
        line: usize,
        name: &'static str,
    },
    /// A library module is spelled `mod.rs`.
    ModFile { file: String },
    /// A `run:` or `uses:` line of the workflow is not the line expected at its position; `expected` is `None`
    /// when no line is expected there. `line` counts from 1.
    WorkflowLine {
        key: &'static str,
        line: usize,
        found: String,
        expected: Option<&'static str>,
    },
    /// The workflow lacks a `run:` or `uses:` line.
    MissingWorkflowLine {
        key: &'static str,
        expected: &'static str,
    },
    /// A job of the workflow breaks a rule of the pull-request range: `job` is its name, empty when no job
    /// is concerned.
    WorkflowRange { job: String, rule: &'static str },
    /// The Cargo configuration defines an alias that is not expected.
    UnlistedAlias { alias: String },
    /// The Cargo configuration lacks an expected alias.
    MissingAlias { alias: &'static str },
    /// A contributor document is not linked from the index that routes to it.
    Unlinked { file: String, index: String },
    /// A relative link of a contributor document names no file of the checkout. `line` counts from 1.
    DeadLink {
        file: String,
        line: usize,
        target: String,
    },
    /// A contributor document tells a reader to run a command that is not a documented one. `line` counts
    /// from 1.
    UnknownCommand {
        file: String,
        line: usize,
        command: String,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnlistedMember { package } => {
                write!(
                    f,
                    "workspace member `{package}` is not a package of the layout"
                )
            }
            Self::MissingMember { package } => {
                write!(f, "the workspace has no member `{package}`")
            }
            Self::UnlistedEdge { from, to, kind } => {
                write!(f, "`{from}` may not depend on `{to}` ({kind} dependency)")
            }
            Self::BuildEdge { from, to } => {
                write!(
                    f,
                    "`{from}` build-depends on `{to}`; no workspace package may build-depend on another"
                )
            }
            Self::Publishable { package } => {
                write!(f, "`{package}` does not declare `publish = false`")
            }
            Self::ForbiddenToken { file, line, token } => {
                write!(f, "{file}:{line}: `{token}` is forbidden in the library")
            }
            Self::ProgramName { file, line } => write!(
                f,
                "{file}:{line}: the program named as `{EXECUTABLE_NAME}` or `{LAUNCHER_NAME}`; write `{PROGRAM_TOKEN}`, or the invoked name a message is given, so it follows the invoked name"
            ),
            Self::ExecutableLiteral { file, line } => write!(
                f,
                "{file}:{line}: the executable's name written as a literal; pass the invoked name down, or name `naming::EXECUTABLE` where `WINTER_INVOKED_AS` is resolved"
            ),
            Self::LauncherCommand {
                file,
                line,
                command,
            } => write!(
                f,
                "{file}:{line}: `winter {command}` names a workspace command the `winter` launcher does not have; write `{PROGRAM_TOKEN} {command}`, or the invoked name a message is given"
            ),
            Self::BinarySpawnToken { file, line, token } => {
                write!(
                    f,
                    "{file}:{line}: `{token}` is forbidden in the binary; only the program port starts, waits on, or signals a child"
                )
            }
            Self::CommandFileName { file, line, name } => {
                write!(
                    f,
                    "{file}:{line}: `{name}` is not named in a command file; it belongs to a domain module"
                )
            }
            Self::TopicFileName { file, line, name } => {
                write!(
                    f,
                    "{file}:{line}: `{name}` is not named in a topic file; the topics are embedded and read nothing at run time"
                )
            }
            Self::ModFile { file } => {
                write!(
                    f,
                    "{file}: a module `x` is `x.rs` with its children in `x/`, never `mod.rs`"
                )
            }
            Self::WorkflowLine {
                key,
                line,
                found,
                expected: Some(expected),
            } => {
                write!(
                    f,
                    "workflow line {line}: `{key} {found}` where `{key} {expected}` is expected"
                )
            }
            Self::WorkflowLine {
                key,
                line,
                found,
                expected: None,
            } => {
                write!(
                    f,
                    "workflow line {line}: `{key} {found}` where no further `{key}` line is expected"
                )
            }
            Self::MissingWorkflowLine { key, expected } => {
                write!(f, "the workflow has no line `{key} {expected}`")
            }
            Self::WorkflowRange { job, rule } if job.is_empty() => {
                write!(f, "the workflow {rule}")
            }
            Self::WorkflowRange { job, rule } => {
                write!(f, "workflow job `{job}` {rule}")
            }
            Self::UnlistedAlias { alias } => {
                write!(
                    f,
                    "the Cargo configuration defines an unexpected alias `{alias}`"
                )
            }
            Self::MissingAlias { alias } => {
                write!(
                    f,
                    "the Cargo configuration does not define the alias `{alias}`"
                )
            }
            Self::Unlinked { file, index } => {
                write!(f, "{file}: not linked from {index}")
            }
            Self::DeadLink { file, line, target } => {
                write!(
                    f,
                    "{file}:{line}: the link to `{target}` names no file of the checkout"
                )
            }
            Self::UnknownCommand {
                file,
                line,
                command,
            } => {
                write!(
                    f,
                    "{file}:{line}: `{command}` is neither a gate command nor a `cargo test -p` call on a workspace package"
                )
            }
        }
    }
}

/// The workspace packages of `metadata`, each with its edges to the others.
pub fn workspace_packages(metadata: &Metadata) -> Vec<Package> {
    let members = metadata.workspace_packages();
    members
        .iter()
        .map(|package| Package {
            name: package.name.to_string(),
            publishable: package
                .publish
                .as_ref()
                .is_none_or(|registries| !registries.is_empty()),
            edges: package
                .dependencies
                .iter()
                .filter(|dependency| {
                    members
                        .iter()
                        .any(|member| member.name.as_str() == dependency.name)
                })
                .map(|dependency| Edge {
                    to: dependency.name.clone(),
                    kind: match dependency.kind {
                        DependencyKind::Normal => EdgeKind::Normal,
                        DependencyKind::Development => EdgeKind::Dev,
                        DependencyKind::Build => EdgeKind::Build,
                        _ => EdgeKind::Unknown,
                    },
                })
                .collect(),
        })
        .collect()
}

/// The member set is exactly the packages of the layout: an extra member fails, and so does a missing one.
pub fn member_set(packages: &[Package]) -> Vec<Violation> {
    let unlisted = packages
        .iter()
        .filter(|package| !MEMBERS.contains(&package.name.as_str()))
        .map(|package| Violation::UnlistedMember {
            package: package.name.clone(),
        });
    let missing = MEMBERS
        .iter()
        .filter(|member| !packages.iter().any(|package| package.name == **member))
        .map(|member| Violation::MissingMember {
            package: (*member).to_owned(),
        });
    unlisted.chain(missing).collect()
}

/// Every edge between workspace packages is one the layout lists, with its kind, and none is a build edge.
pub fn edges(packages: &[Package]) -> Vec<Violation> {
    let mut violations = Vec::new();
    for package in packages {
        for edge in &package.edges {
            let from = package.name.clone();
            let to = edge.to.clone();
            if edge.kind == EdgeKind::Build {
                violations.push(Violation::BuildEdge { from, to });
            } else if !ALLOWED_EDGES.contains(&(package.name.as_str(), edge.to.as_str(), edge.kind))
            {
                violations.push(Violation::UnlistedEdge {
                    from,
                    to,
                    kind: edge.kind,
                });
            }
        }
    }
    violations
}

/// The packages that are never published declare `publish = false`.
pub fn unpublished(packages: &[Package]) -> Vec<Violation> {
    packages
        .iter()
        .filter(|package| UNPUBLISHED.contains(&package.name.as_str()) && package.publishable)
        .map(|package| Violation::Publishable {
            package: package.name.clone(),
        })
        .collect()
}

/// Whether `component` is the static launcher handoff: only handoff 1 and the workspace executable.
pub fn component_declaration(component: &str) -> bool {
    let declaration = toml::from_str::<toml::Table>(component).ok();
    declaration.is_some_and(|t| {
        t.len() == 2
            && t.get("handoff").and_then(toml::Value::as_integer) == Some(1)
            && t.get("executable").and_then(toml::Value::as_str) == Some(CLI)
    })
}

/// Checks the source manifests of the release packages and the static launcher handoff.
pub fn release_declaration(root: &str, manifests: &[(&str, &str)], component: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let parse = |text: &str| {
        toml::from_str::<toml::Table>(text)
            .ok()
            .map(toml::Value::Table)
    };
    let root = parse(root);
    let workspace = root
        .as_ref()
        .and_then(|v| v.get("workspace"))
        .and_then(|v| v.get("package"));
    if workspace
        .and_then(|v| v.get("repository"))
        .and_then(toml::Value::as_str)
        .is_none_or(str::is_empty)
        || workspace
            .and_then(|v| v.get("publish"))
            .and_then(toml::Value::as_bool)
            != Some(false)
        || workspace
            .and_then(|v| v.get("version"))
            .and_then(toml::Value::as_str)
            .is_none()
    {
        errors.push("workspace package metadata is invalid".into());
    }
    if root
        .as_ref()
        .and_then(|v| v.get("profile"))
        .and_then(|v| v.get("dist"))
        .and_then(|v| v.get("inherits"))
        .and_then(toml::Value::as_str)
        != Some("release")
    {
        errors.push("dist profile must inherit release".into());
    }
    for (name, text) in manifests {
        let manifest = parse(text);
        let package = manifest.as_ref().and_then(|v| v.get("package"));
        for field in ["version", "repository", "publish"] {
            if package
                .and_then(|v| v.get(field))
                .and_then(|v| v.get("workspace"))
                .and_then(toml::Value::as_bool)
                != Some(true)
            {
                errors.push(format!("{name}: {field} must inherit from workspace"));
            }
        }
        if package
            .and_then(|v| v.get("metadata"))
            .and_then(|v| v.get("dist"))
            .and_then(|v| v.get("dist"))
            .and_then(toml::Value::as_bool)
            != Some(*name == CLI)
        {
            errors.push(format!("{name}: incorrect distribution eligibility"));
        }
    }
    if !component_declaration(component) {
        errors
            .push("component.toml must contain only handoff 1 and the workspace executable".into());
    }
    errors
}

/// The forbidden tokens of one library source. `file` is its path from the repository root, with `/` between
/// components, and `source` its text.
///
/// The scan is over the text as it stands: a test module is checked like the rest, and so is a comment. A token
/// that overlaps one reported before it on its line is the same offence and is not reported again; of two that
/// start at the same place the longer is the one reported.
pub fn forbidden_tokens(file: &str, source: &str) -> Vec<Violation> {
    let ports = PORT_TOKENS
        .into_iter()
        .filter(|(_, allowed)| !allowed.contains(&file))
        .map(|(token, _)| token);
    let tokens: Vec<&'static str> = FORBIDDEN_TOKENS.into_iter().chain(ports).collect();
    token_hits(source, &tokens)
        .into_iter()
        .map(|(line, token)| Violation::ForbiddenToken {
            file: file.to_owned(),
            line,
            token,
        })
        .collect()
}

/// The spawn-boundary tokens of one binary source: the start of a child, the wait on one, and a signal to one,
/// which only the program port of the library does. `file` and `source` are as [`forbidden_tokens`] takes them,
/// and the scan is as literal: a test module and a comment are checked like the rest.
pub fn binary_spawn_tokens(file: &str, source: &str) -> Vec<Violation> {
    token_hits(source, &BINARY_SPAWN_TOKENS)
        .into_iter()
        .map(|(line, token)| Violation::BinarySpawnToken {
            file: file.to_owned(),
            line,
            token,
        })
        .collect()
}

/// Each place a token of `tokens` starts in `source`, as its line, counted from 1, and the token. A token that
/// overlaps one reported before it on its line is not reported again; of two that start at the same place the
/// longer is the one reported.
fn token_hits(source: &str, tokens: &[&'static str]) -> Vec<(usize, &'static str)> {
    let mut hits = Vec::new();
    for (index, text) in source.lines().enumerate() {
        let mut found: Vec<(usize, &'static str)> = tokens
            .iter()
            .flat_map(|token| {
                text.match_indices(token)
                    .map(move |(start, _)| (start, *token))
            })
            .collect();
        found.sort_by_key(|(start, token)| (*start, std::cmp::Reverse(token.len())));

        let mut covered = 0;
        for (start, token) in found {
            let end = start + token.len();
            if start >= covered {
                hits.push((index + 1, token));
            }
            covered = covered.max(end);
        }
    }
    hits
}

/// The names of [`COMMAND_FILE_NAMES`] that one command file holds: one violation for each line and each name
/// the line holds, however often it holds it. `file` and `source` are as [`forbidden_tokens`] takes them; a
/// file that is not under the directory of the command files has no violation.
///
/// The scan is over the text as it stands: a test module is checked like the rest, and so is a comment. It finds
/// the listed names and nothing else. A command file that holds none of them may still carry logic of its own or
/// call a module the list does not hold. It may also reach what the names stand for: an item of a listed module
/// through a re-export, by name or through a glob import of the crate root; a crate under another name, as after
/// `use toml as t;`; and the port through the handles of the context, whose methods are called with no type of
/// the port named. None of that is seen here.
pub fn command_file_names(file: &str, source: &str) -> Vec<Violation> {
    if !file.starts_with(COMMAND_FILES) {
        return Vec::new();
    }
    let mut violations = Vec::new();
    for (index, text) in source.lines().enumerate() {
        for name in COMMAND_FILE_NAMES {
            if text.contains(name) {
                violations.push(Violation::CommandFileName {
                    file: file.to_owned(),
                    line: index + 1,
                    name,
                });
            }
        }
    }
    violations
}

/// A topic file names none of the names of a command file, no file access, and no environment access. `file` is
/// a path as [`forbidden_tokens`] takes it; any other file has no violation.
pub fn topic_file_names(file: &str, source: &str) -> Vec<Violation> {
    if !TOPIC_FILES.contains(&file) {
        return Vec::new();
    }
    let mut violations = Vec::new();
    for (index, text) in source.lines().enumerate() {
        for name in COMMAND_FILE_NAMES.into_iter().chain(TOPIC_FILE_EXTRA_NAMES) {
            if text.contains(name) {
                violations.push(Violation::TopicFileName {
                    file: file.to_owned(),
                    line: index + 1,
                    name,
                });
            }
        }
    }
    violations
}

/// The executable's name, which guidance and messages do not name a command by.
const EXECUTABLE_NAME: &str = "winter-workspace";
/// The token guidance and messages name the program by, replaced with the invoked name when printed.
const PROGRAM_TOKEN: &str = "%program%";

/// The lines that may name the program by the executable's name: each describes a program the library starts
/// or refuses to start, not a command for the reader to type. A file and a text its line holds.
const EXECUTABLE_COMMANDS: [(&str, &str); 4] = [
    (
        "crates/core/src/services/tmux/up.rs",
        "\"could not start `winter-workspace service status {pattern} --json`",
    ),
    (
        "crates/core/src/termination.rs",
        "\"this winter-workspace resolved workspace {}",
    ),
    (
        "crates/core/src/termination.rs",
        "by an enclosing winter-workspace call;",
    ),
    (
        "crates/core/src/termination.rs",
        "refusing to run winter-workspace there\"",
    ),
];

/// The launcher's form of the program's name, which guidance and messages do not hard-code either.
const LAUNCHER_NAME: &str = "winter workspace";

/// The `winter` launcher, which runs this program as `winter workspace` and has no workspace command of its own.
const LAUNCHER: &str = "winter";

/// The lines that may write `winter` before a workspace command's name, for they name no command to type: a span
/// name, which is `winter` and the command path, and the reflog message a reset writes. A file and a text its line
/// holds.
const LAUNCHER_SPELLINGS: [(&str, &str); 2] = [
    (
        "crates/core/topics/tracing.md",
        "- The span name, `winter` and the command path, as in `winter env index`",
    ),
    (
        "crates/core/src/git/env_reset.rs",
        "\"-m\", \"winter env reset\"",
    ),
];

/// The workspace command `winter` names at byte `at` of `text`, when `winter` stands there as a word and the word
/// after it, on this line or, past a line end or a Rust string's continuation, at the start of `next`, is one of
/// `commands`.
fn launcher_command<'t>(
    text: &'t str,
    at: usize,
    next: Option<&'t str>,
    rust: bool,
    commands: &[&str],
) -> Option<&'t str> {
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/' | '.');
    if text[..at].chars().next_back().is_some_and(word) {
        return None;
    }
    let rest = &text[at + LAUNCHER.len()..];
    let after = match rest.strip_prefix(' ') {
        Some(after) if rust && after.trim_end() == "\\" => next?.trim_start(),
        Some(after) => after,
        None if rest.is_empty() || (rust && rest.trim() == "\\") => {
            next?.trim_start().trim_start_matches('"')
        }
        None => return None,
    };
    let end = after
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(after.len());
    let command = &after[..end];
    (!command.is_empty() && commands.contains(&command)).then_some(command)
}

/// Whether `c` can begin what follows a program name in a command: a subcommand, an option, or a placeholder.
fn begins_argument(c: char) -> bool {
    c.is_ascii_lowercase() || matches!(c, '-' | '<' | '{')
}

/// Whether `rest`, the text after a program name on its line, makes the name a command or the name of the program
/// in prose: a space and an argument; when `sentence`, a full stop that ends a sentence or the line; or, with `next`
/// the following
/// line, the end of the line (in a Rust source, a string continued with a backslash) when `next` begins with an
/// argument, so a command wrapped after the name is caught.
fn names_program(rest: &str, next: Option<&str>, rust: bool, sentence: bool) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        Some(' ') => {
            let after = chars.as_str();
            if rust && after.trim_end() == "\\" {
                return wrapped(next);
            }
            after.chars().next().is_some_and(begins_argument)
        }
        Some('.') => sentence && chars.next().is_none_or(char::is_whitespace),
        Some('\\') if rust && chars.as_str().trim().is_empty() => wrapped(next),
        None => wrapped(next),
        _ => false,
    }
}

/// Whether `next`, the line after one that ends in a program name, begins with an argument.
fn wrapped(next: Option<&str>) -> bool {
    next.and_then(|line| line.trim_start().trim_start_matches('"').chars().next())
        .is_some_and(begins_argument)
}

/// Each line of one topic source or one library or binary source that names a command by the program's name
/// instead of the program token: `winter-workspace` or `winter workspace` followed by a space and a subcommand, an
/// option, or a placeholder (a format argument included), or wrapped onto the next line before one; or
/// `winter-workspace` ending a sentence. `file` is its path as [`forbidden_tokens`] takes it. A Rust source is
/// read as [`product_lines`] answers it, and neither a comment line nor a file of tests is read; a topic is read
/// whole. The lines of [`EXECUTABLE_COMMANDS`] pass.
///
/// A line that writes `winter` as a word before one of `commands`, the workspace's top-level commands, is reported
/// too: the launcher has no such command. The lines of [`LAUNCHER_SPELLINGS`] pass.
pub fn program_names(file: &str, source: &str, commands: &[&str]) -> Vec<Violation> {
    let rust = Path::new(file).extension().is_some_and(|ext| ext == "rs");
    if rust && (file.ends_with("tests.rs") || file.contains("/tests/")) {
        return Vec::new();
    }
    let lines: Vec<&str> = source.lines().collect();
    let read: Vec<(usize, &str)> = if rust {
        product_lines(source)
    } else {
        lines.iter().copied().enumerate().collect()
    };
    let mut violations = Vec::new();
    for (index, text) in read {
        if rust && text.trim_start().starts_with("//") {
            continue;
        }
        let next = lines.get(index + 1).copied();
        let names_command = [EXECUTABLE_NAME, LAUNCHER_NAME].iter().any(|name| {
            text.match_indices(name).any(|(at, _)| {
                names_program(
                    &text[at + name.len()..],
                    next,
                    rust,
                    *name == EXECUTABLE_NAME,
                )
            })
        });
        let allowed = EXECUTABLE_COMMANDS
            .iter()
            .any(|(allowed, held)| *allowed == file && text.contains(held));
        if names_command && !allowed {
            violations.push(Violation::ProgramName {
                file: file.to_owned(),
                line: index + 1,
            });
        }
        let spelled = LAUNCHER_SPELLINGS
            .iter()
            .any(|(allowed, held)| *allowed == file && text.contains(held));
        let command = text
            .match_indices(LAUNCHER)
            .find_map(|(at, _)| launcher_command(text, at, next, rust, commands));
        if let Some(command) = command.filter(|_| !spelled) {
            violations.push(Violation::LauncherCommand {
                file: file.to_owned(),
                line: index + 1,
                command: command.to_owned(),
            });
        }
    }
    violations
}

/// The lines of the library and binary sources that may write the executable's name as a string literal, each a
/// file and a text its line holds: the one fallback for the invoked name, the nested child the program starts by
/// its executable's name, and the telemetry names a trace is recorded under, which do not follow the invocation.
const EXECUTABLE_LITERALS: [(&str, &str); 4] = [
    (
        "crates/core/src/naming.rs",
        "pub const EXECUTABLE: &str = \"winter-workspace\";",
    ),
    (
        "crates/core/src/programs.rs",
        "Self::Workspace => \"winter-workspace\",",
    ),
    (
        "crates/core/src/trace.rs",
        "const DEFAULT_SERVICE_NAME: &str = \"winter-workspace\";",
    ),
    (
        "crates/cli/src/trace.rs",
        "const SCOPE: &str = \"winter-workspace\";",
    ),
];

/// Each line of one library or binary source that writes the executable's name as a string literal, so that no
/// code names the program by a default in place of the invoked name it is given. `file` is its path as
/// [`forbidden_tokens`] takes it. A source is read as [`product_lines`] answers it, and neither a comment line
/// nor a file of tests is read. The lines of [`EXECUTABLE_LITERALS`] pass.
pub fn executable_literals(file: &str, source: &str) -> Vec<Violation> {
    if file.ends_with("tests.rs") || file.contains("/tests/") {
        return Vec::new();
    }
    let literal = format!("\"{EXECUTABLE_NAME}\"");
    let mut violations = Vec::new();
    for (index, text) in product_lines(source) {
        if text.trim_start().starts_with("//") || !text.contains(&literal) {
            continue;
        }
        let allowed = EXECUTABLE_LITERALS
            .iter()
            .any(|(allowed, held)| *allowed == file && text.contains(held));
        if !allowed {
            violations.push(Violation::ExecutableLiteral {
                file: file.to_owned(),
                line: index + 1,
            });
        }
    }
    violations
}

/// The lines of a Rust `source` outside every item annotated `#[cfg(test)]`, each with its index from 0. The
/// annotated item runs from the attribute through the further attributes after it to the `;` that ends a
/// declaration such as `mod tests;`, or to the brace that closes the body it opens. Braces inside comments and
/// string, raw string, and character literals are not counted. The lines after the item are read again, so
/// product code after an early test module is still scanned.
pub fn product_lines(source: &str) -> Vec<(usize, &str)> {
    let lines: Vec<&str> = source.lines().collect();
    let mut kept = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let text = lines[index];
        let Some(rest) = text.trim_start().strip_prefix("#[cfg(test)]") else {
            kept.push((index, text));
            index += 1;
            continue;
        };
        index = item_end(&lines, index, rest) + 1;
    }
    kept
}

/// The index of the last line of the item whose text begins with `first`, the rest of line `start` after its
/// attribute.
fn item_end(lines: &[&str], start: usize, first: &str) -> usize {
    let mut braces = Braces::default();
    let mut text = first;
    let mut index = start;
    loop {
        if braces.scan(text) {
            return index;
        }
        index += 1;
        let Some(line) = lines.get(index) else {
            return lines.len().saturating_sub(1);
        };
        text = line;
    }
}

/// The state of a scan for the end of an item across its lines.
#[derive(Default)]
struct Braces {
    depth: usize,
    opened: bool,
    /// The number of `#` of the raw string the scan is inside, or `None` outside one.
    raw: Option<usize>,
    /// Inside a block comment, at this depth.
    comment: usize,
    string: bool,
}

impl Braces {
    /// Scans `line`, answering whether the item ends on it.
    fn scan(&mut self, line: &str) -> bool {
        let bytes = line.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            let rest = &bytes[at..];
            if self.comment > 0 {
                if rest.starts_with(b"*/") {
                    self.comment -= 1;
                    at += 2;
                } else if rest.starts_with(b"/*") {
                    self.comment += 1;
                    at += 2;
                } else {
                    at += 1;
                }
                continue;
            }
            if let Some(hashes) = self.raw {
                let mut end = vec![b'"'];
                end.extend(std::iter::repeat_n(b'#', hashes));
                if rest.starts_with(&end) {
                    self.raw = None;
                    at += end.len();
                } else {
                    at += 1;
                }
                continue;
            }
            if self.string {
                match rest[0] {
                    b'\\' => at += 2,
                    b'"' => {
                        self.string = false;
                        at += 1;
                    }
                    _ => at += 1,
                }
                continue;
            }
            if rest.starts_with(b"//") {
                break;
            }
            if rest.starts_with(b"/*") {
                self.comment = 1;
                at += 2;
                continue;
            }
            if rest[0] == b'r' && (at == 0 || !is_ident(bytes[at - 1])) {
                let hashes = rest[1..].iter().take_while(|b| **b == b'#').count();
                if rest.get(1 + hashes) == Some(&b'"') {
                    self.raw = Some(hashes);
                    at += 2 + hashes;
                    continue;
                }
            }
            match rest[0] {
                b'"' => {
                    self.string = true;
                    at += 1;
                }
                b'\'' => at += char_literal(rest),
                b'{' => {
                    self.depth += 1;
                    self.opened = true;
                    at += 1;
                }
                b'}' => {
                    self.depth = self.depth.saturating_sub(1);
                    at += 1;
                    if self.opened && self.depth == 0 {
                        return true;
                    }
                }
                b';' if !self.opened => return true,
                _ => at += 1,
            }
        }
        false
    }
}

/// Whether `byte` may continue an identifier.
fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// How many bytes of `rest`, which begins with `'`, a character literal takes: the whole literal, or one byte for
/// the quote of a lifetime or label.
fn char_literal(rest: &[u8]) -> usize {
    if rest.get(1) == Some(&b'\\') {
        return rest[2..]
            .iter()
            .position(|b| *b == b'\'')
            .map_or(1, |end| end + 3);
    }
    // The quote is one byte of a line, so what follows it is the rest of that line, whole characters.
    let width = std::str::from_utf8(&rest[1..])
        .ok()
        .and_then(|tail| tail.chars().next())
        .map_or(1, char::len_utf8);
    if rest.get(1 + width) == Some(&b'\'') {
        width + 2
    } else {
        1
    }
}

/// No library module is spelled `mod.rs`. `file` is a path as [`forbidden_tokens`] takes it.
pub fn module_file(file: &str) -> Vec<Violation> {
    if file.rsplit('/').next() == Some("mod.rs") {
        vec![Violation::ModFile {
            file: file.to_owned(),
        }]
    } else {
        Vec::new()
    }
}

/// The `run:` lines of the CI workflow are the bootstrap, full gate and note check, then the notices job's bootstrap,
/// tool bootstrap and notices check, then the other jobs' lines as `WORKFLOW_RUNS` lists them, in order, and its `uses:` lines are the checkout action at its full commit id. `workflow` is the text of the workflow file.
///
/// The text is read by lines, not as YAML: a `run:` or `uses:` line is one that starts with that key after its
/// leading spaces and an optional `- `, and its value ends before a ` #` comment.
pub fn workflow(workflow: &str) -> Vec<Violation> {
    let mut violations = workflow_lines(workflow, "run:", &WORKFLOW_RUNS);
    violations.extend(workflow_lines(workflow, "uses:", &WORKFLOW_USES));
    violations.extend(workflow_range(workflow));
    violations
}

/// What a line of the range job holds besides its `run:` line: the pull-request condition, the whole history, and
/// the two revisions, each a line of the job once the spaces before it and a `${{ }}` wrapper are dropped.
const RANGE_JOB_LINES: [(&str, &str); 4] = [
    (
        "if: github.event_name == 'pull_request'",
        "does not run only on a pull request",
    ),
    ("fetch-depth: 0", "does not fetch the whole history"),
    (
        "BASE: github.event.pull_request.base.sha",
        "does not take BASE from the pull request's base commit",
    ),
    (
        "HEAD: github.event.pull_request.head.sha",
        "does not take HEAD from the pull request's head commit",
    ),
];

/// The name of the one job that supplies the range.
const RANGE_JOB: &str = "notes-owed";

/// The tokens that supply the pull-request range or consume it.
const RANGE_TOKENS: [&str; 3] = [
    "cargo dev notes owed",
    "github.event.pull_request.base.sha",
    "github.event.pull_request.head.sha",
];

/// Only the `notes-owed` job, which runs `cargo dev notes owed`, supplies the range: it runs on a pull request alone, fetches
/// the whole history and takes both revisions from the pull request. No other job names the command or either
/// revision, so a branch check validates the tree without a range.
fn workflow_range(workflow: &str) -> Vec<Violation> {
    let mut jobs: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut in_jobs = false;
    for line in workflow.lines() {
        if !line.starts_with(' ') && !line.trim().is_empty() {
            in_jobs = line.trim_end() == "jobs:";
        } else if in_jobs && let Some(name) = job_name(line) {
            jobs.push((name, Vec::new()));
        } else if in_jobs
            && let Some((_, lines)) = jobs.last_mut()
            && !line.trim_start().starts_with('#')
        {
            lines.push(line.split(" #").next().unwrap_or(line).trim());
        }
    }

    let normalized = |line: &str| line.replace("${{ ", "").replace(" }}", "");
    let mut violations = Vec::new();
    let mut supplier = false;
    for (name, lines) in &jobs {
        let names = |token: &str| lines.iter().any(|line| line.contains(token));
        if *name == RANGE_JOB {
            supplier = names(RANGE_TOKENS[0]);
            for (expected, rule) in RANGE_JOB_LINES {
                if !lines.iter().any(|line| normalized(line) == expected) {
                    violations.push(Violation::WorkflowRange {
                        job: (*name).to_owned(),
                        rule,
                    });
                }
            }
        } else if RANGE_TOKENS.iter().any(|token| names(token)) {
            violations.push(Violation::WorkflowRange {
                job: (*name).to_owned(),
                rule: "supplies the pull-request range; only the `notes-owed` job may",
            });
        }
    }
    if !supplier {
        violations.push(Violation::WorkflowRange {
            job: String::new(),
            rule: "has no `notes-owed` job that runs `cargo dev notes owed`",
        });
    }
    violations
}

/// The name of the job a line opens: a key two spaces in, with nothing after its colon.
fn job_name(line: &str) -> Option<&str> {
    let name = line.strip_prefix("  ")?.strip_suffix(':')?;
    (!name.is_empty() && !name.starts_with(' ') && !name.contains([' ', ':'])).then_some(name)
}

fn workflow_lines(workflow: &str, key: &'static str, expected: &[&'static str]) -> Vec<Violation> {
    let found: Vec<(usize, &str)> = workflow
        .lines()
        .enumerate()
        .filter_map(|(index, text)| {
            let text = text.trim_start_matches(' ');
            let value = text.strip_prefix("- ").unwrap_or(text).strip_prefix(key)?;
            let value = value.split(" #").next().unwrap_or(value);
            Some((index + 1, value.trim()))
        })
        .collect();

    let mut violations = Vec::new();
    for position in 0..found.len().max(expected.len()) {
        match (found.get(position), expected.get(position).copied()) {
            (Some((_, value)), Some(expected)) if *value == expected => {}
            (Some((line, value)), expected) => violations.push(Violation::WorkflowLine {
                key,
                line: *line,
                found: (*value).to_owned(),
                expected,
            }),
            (None, Some(expected)) => {
                violations.push(Violation::MissingWorkflowLine { key, expected });
            }
            (None, None) => {}
        }
    }
    violations
}

/// The names the `[alias]` table of a Cargo configuration defines. `config` is the text of the file; a file
/// without the table defines none.
pub fn alias_names(config: &str) -> Result<BTreeSet<String>, toml::de::Error> {
    let config: toml::Table = toml::from_str(config)?;
    Ok(config
        .get("alias")
        .and_then(toml::Value::as_table)
        .map(|aliases| aliases.keys().cloned().collect())
        .unwrap_or_default())
}

/// The Cargo configuration defines exactly the expected aliases. `names` is what [`alias_names`] answers.
pub fn aliases(names: &BTreeSet<String>) -> Vec<Violation> {
    let unlisted = names
        .iter()
        .filter(|name| !ALIASES.contains(&name.as_str()))
        .map(|name| Violation::UnlistedAlias {
            alias: name.clone(),
        });
    let missing = ALIASES
        .into_iter()
        .filter(|alias| !names.contains(*alias))
        .map(|alias| Violation::MissingAlias { alias });
    unlisted.chain(missing).collect()
}

/// Whether `file`, a path from the repository root, is a document the context rules read: the entry point, or
/// a Markdown file of the context tree.
pub fn is_context_document(file: &str) -> bool {
    file == ENTRY_POINT || (file.starts_with(CONTEXT_TREE) && file.ends_with(".md"))
}

/// The document that routes to `file`, a document of the context tree: the index of its directory, for an
/// index the index of the directory above, and for the index of the tree the entry point.
fn routed_from(file: &str) -> String {
    let (directory, name) = file.rsplit_once('/').unwrap_or(("", file));
    if name != INDEX {
        return format!("{directory}/{INDEX}");
    }
    match directory.rsplit_once('/') {
        Some((above, _)) => format!("{above}/{INDEX}"),
        None => ENTRY_POINT.to_owned(),
    }
}

/// The lines of `text` outside fenced code blocks, each with its number from 1.
fn prose_lines(text: &str) -> Vec<(usize, &str)> {
    let mut fenced = false;
    let mut lines = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if is_fence(line) {
            fenced = !fenced;
        } else if !fenced {
            lines.push((index + 1, line));
        }
    }
    lines
}

fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

/// The code spans of one line: the text between each pair of backticks.
fn code_spans(line: &str) -> Vec<&str> {
    line.split('`').skip(1).step_by(2).collect()
}

/// `line` with its code spans left out.
fn without_code_spans(line: &str) -> String {
    line.split('`').step_by(2).collect::<Vec<_>>().join(" ")
}

/// The targets of the inline links of `text`, each with the number of its line from 1. Fenced code blocks and
/// code spans hold no link.
pub fn link_targets(text: &str) -> Vec<(usize, String)> {
    let mut targets = Vec::new();
    for (line, content) in prose_lines(text) {
        let content = without_code_spans(content);
        for (start, _) in content.match_indices("](") {
            let rest = &content[start + 2..];
            let Some(end) = rest.find(')') else { continue };
            let target = rest[..end].split_whitespace().next().unwrap_or_default();
            let target = target.trim_start_matches('<').trim_end_matches('>');
            targets.push((line, target.to_owned()));
        }
    }
    targets
}

/// Where a link target leads.
enum Destination {
    /// Out of the checkout's files: another site, or a place in the document itself. Not checked.
    Elsewhere,
    /// A path from the repository root.
    File(String),
    /// Above the repository root.
    Outside,
}

/// Where `target`, a link target of the document `file`, leads. A fragment is not part of the path.
fn destination(file: &str, target: &str) -> Destination {
    let path = target.split('#').next().unwrap_or_default();
    if path.is_empty() || target.contains("://") || target.starts_with("mailto:") {
        return Destination::Elsewhere;
    }
    let mut parts: Vec<&str> = if path.starts_with('/') {
        Vec::new()
    } else {
        file.split('/').collect()
    };
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Destination::Outside;
                }
            }
            part => parts.push(part),
        }
    }
    Destination::File(parts.join("/"))
}

/// Whether the document `text`, at `file`, links to the file `to`.
fn links_to(file: &str, text: &str, to: &str) -> bool {
    link_targets(text).iter().any(
        |(_, target)| matches!(destination(file, target), Destination::File(path) if path == to),
    )
}

/// Every document of the context tree is linked from the index that routes to it: a document from the index
/// of its directory, an index from the index of the directory above, and the index of the tree from the entry
/// point. `documents` are the documents [`is_context_document`] accepts, each as its path from the repository
/// root and its text.
pub fn reachable(documents: &[(String, String)]) -> Vec<Violation> {
    documents
        .iter()
        .filter(|(file, _)| file != ENTRY_POINT)
        .filter_map(|(file, _)| {
            let index = routed_from(file);
            let linked = documents
                .iter()
                .any(|(from, text)| *from == index && links_to(from, text, file));
            (!linked).then(|| Violation::Unlinked {
                file: file.clone(),
                index,
            })
        })
        .collect()
}

/// Every relative link of the document `text`, at `file`, names a file of the checkout. `files` are the
/// checkout's files as paths from the repository root.
pub fn links_resolve(file: &str, text: &str, files: &BTreeSet<String>) -> Vec<Violation> {
    link_targets(text)
        .into_iter()
        .filter(|(_, target)| match destination(file, target) {
            Destination::Elsewhere => false,
            Destination::File(path) => !files.contains(&path),
            Destination::Outside => true,
        })
        .map(|(line, target)| Violation::DeadLink {
            file: file.to_owned(),
            line,
            target,
        })
        .collect()
}

/// The lines inside the fenced code blocks of `text` that are not blank, trimmed, each with its number from 1.
pub fn fenced_lines(text: &str) -> Vec<(usize, String)> {
    let mut fenced = false;
    let mut lines = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if is_fence(line) {
            fenced = !fenced;
        } else if fenced && !line.trim().is_empty() {
            lines.push((index + 1, line.trim().to_owned()));
        }
    }
    lines
}

/// The lines of the part of `text` under the second-level heading `heading`, up to the next heading of that
/// level, each with its number from 1.
fn part<'a>(text: &'a str, heading: &str) -> Vec<(usize, &'a str)> {
    text.lines()
        .enumerate()
        .skip_while(|(_, line)| line.strip_prefix("## ").map(str::trim) != Some(heading))
        .skip(1)
        .take_while(|(_, line)| !line.starts_with("## "))
        .map(|(index, line)| (index + 1, line))
        .collect()
}

/// The cells of a table line, or `None` for a line that is no table line.
fn cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.trim().strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(str::trim).collect())
}

/// The rows of the tables among `lines`, each as its cells: a table line that is neither the line under a
/// header nor the header above it.
fn table_rows<'a>(lines: &[(usize, &'a str)]) -> Vec<(usize, Vec<&'a str>)> {
    let is_rule = |cells: &[&str]| {
        cells
            .iter()
            .all(|cell| !cell.is_empty() && cell.chars().all(|c| matches!(c, '-' | ':')))
    };
    let tabled: Vec<(usize, Vec<&str>)> = lines
        .iter()
        .filter_map(|(line, text)| Some((*line, cells(text)?)))
        .collect();
    let mut rows = Vec::new();
    for (position, (line, row)) in tabled.iter().enumerate() {
        let heads = tabled
            .get(position + 1)
            .is_some_and(|(next, cells)| *next == line + 1 && is_rule(cells));
        if !heads && !is_rule(row) {
            rows.push((*line, row.clone()));
        }
    }
    rows
}

/// `cell` without the backticks of a code span that is all it holds.
fn unquoted(cell: &str) -> &str {
    cell.strip_prefix('`')
        .and_then(|cell| cell.strip_suffix('`'))
        .unwrap_or(cell)
}

/// The commands of the Commands and Tools parts of the verifiability matrix `text`, each with the number of
/// its line from 1: the whole second cell of every row of the Commands part, and every code span of either
/// part that starts with the word `cargo`.
pub fn matrix_commands(text: &str) -> Vec<(usize, String)> {
    let commands_part = part(text, COMMANDS_PART);
    let rows = table_rows(&commands_part);
    let mut commands: Vec<(usize, String)> = rows
        .iter()
        .map(|(line, cells)| {
            let command = cells.get(1).copied().unwrap_or_default();
            (*line, unquoted(command).to_owned())
        })
        .collect();

    let in_row = |line: usize| rows.iter().any(|(row, _)| *row == line);
    for (line, content) in commands_part.into_iter().chain(part(text, TOOLS_PART)) {
        if in_row(line) {
            continue;
        }
        for span in code_spans(content) {
            if span.split_whitespace().next() == Some("cargo") {
                commands.push((line, span.to_owned()));
            }
        }
    }
    commands.sort();
    commands
}

/// The method ids of the Commands part of the verifiability matrix `text`, in order: the first cell of every
/// row.
pub fn matrix_command_ids(text: &str) -> Vec<String> {
    first_cells(text, COMMANDS_PART)
}

/// The tool ids of the Tools part of the verifiability matrix `text`, in order: the first cell of every row.
pub fn matrix_tool_ids(text: &str) -> Vec<String> {
    first_cells(text, TOOLS_PART)
}

fn first_cells(text: &str, heading: &str) -> Vec<String> {
    table_rows(&part(text, heading))
        .into_iter()
        .map(|(_, cells)| unquoted(cells.first().copied().unwrap_or_default()).to_owned())
        .collect()
}

/// The entries of the Manual testing part of the verifiability matrix `text`, in order: each third-level
/// heading of the part gives an entry, whose id is the first code span of the heading and whose text is what
/// follows it up to the next heading.
pub fn matrix_manual_methods(text: &str) -> Vec<(String, String)> {
    let mut methods: Vec<(String, String)> = Vec::new();
    for (_, line) in part(text, MANUAL_PART) {
        if let Some(heading) = line.strip_prefix("### ") {
            let id = code_spans(heading).first().copied().unwrap_or(heading);
            methods.push((id.to_owned(), String::new()));
        } else if let Some((_, body)) = methods.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    methods
}

/// Whether `command` is one a contributor document may tell a reader to run: a gate command, the bless command
/// without arguments, the release check, verification or body of one tag, the release smoke of one directory, target and tag, `cargo scenarios` with or without one filter,
/// the release notes cut of one stable version, the read-only `gh` lookups of the pre-tag check, or a
/// `cargo test -p` call that names a workspace package.
fn is_documented_command(command: &str) -> bool {
    let words: Vec<&str> = command.split_whitespace().collect();
    DOCUMENTED_COMMANDS.contains(&words.join(" ").as_str())
        || matches!(
            words.as_slice(),
            ["cargo", "dev", "release", "check" | "verify" | "body", _]
                | ["cargo", "dev", "release", "smoke", _, _, _]
        )
        || matches!(words.as_slice(), ["cargo", "dev", "notes", "cut", version] if is_stable_version(version))
        || is_pre_tag_lookup(&words)
        || matches!(words.as_slice(), ["cargo", "scenarios", filter] if !filter.starts_with('-'))
        || matches!(words.as_slice(), ["cargo", "test", "-p", package, ..] if MEMBERS.contains(package))
}

/// Whether `text` is `X.Y.Z` with numeric parts.
fn is_stable_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

/// Whether `words` are one of the two read-only `gh` lookups of the pre-tag check: the push runs of
/// `check.yml` for one commit of one repository, or the jobs of one run reduced to the `dist` conclusion.
fn is_pre_tag_lookup(words: &[&str]) -> bool {
    matches!(
        words,
        [
            "gh",
            "run",
            "list",
            "--repo",
            _,
            "--workflow",
            "check.yml",
            "--event",
            "push",
            "--commit",
            _,
            "--json",
            "databaseId"
        ] | [
            "gh",
            "run",
            "view",
            _,
            "--repo",
            _,
            "--json",
            "jobs",
            "--jq",
            r#"'.jobs[]|select(.name=="dist")|.conclusion'"#
        ]
    )
}

/// Every command a contributor document tells a reader to run is a documented one. `commands` are the command
/// lines of the document `file`, as [`fenced_lines`] or [`matrix_commands`] answers them.
pub fn documented_commands(file: &str, commands: &[(usize, String)]) -> Vec<Violation> {
    commands
        .iter()
        .filter(|(_, command)| !is_documented_command(command))
        .map(|(line, command)| Violation::UnknownCommand {
            file: file.to_owned(),
            line: *line,
            command: command.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_rules_reject_invalid_metadata_and_component_fields() {
        let root = r#"
[workspace.package]
version = "1.2.3-rc.1"
repository = "https://github.com/c5xlabs/winter-workspace"
publish = false
[profile.dist]
inherits = "release"
"#;
        let cli = "[package]\nversion.workspace = true\nrepository.workspace = true\npublish.workspace = true\n[package.metadata.dist]\ndist = true\n";
        let core = cli.replace("dist = true", "dist = false");
        let component = "handoff = 1\nexecutable = \"winter-workspace\"\n";
        let manifests = [(CLI, cli), (CORE, core.as_str())];
        assert_eq!(
            release_declaration(root, &manifests, component),
            Vec::<String>::new()
        );
        let fork = root.replace(
            "https://github.com/c5xlabs/winter-workspace",
            "https://github.com/example/fork",
        );
        assert_eq!(
            release_declaration(&fork, &manifests, component),
            Vec::<String>::new()
        );
        for field in ["version", "repository", "publish"] {
            let changed = cli.replace(
                &format!("{field}.workspace = true"),
                &format!("{field}.workspace = false"),
            );
            assert_eq!(
                release_declaration(root, &[(CLI, &changed)], component),
                [format!("{CLI}: {field} must inherit from workspace")]
            );
        }
        assert_eq!(
            release_declaration(root, &[(CLI, &core)], component),
            [format!("{CLI}: incorrect distribution eligibility")]
        );
        assert_eq!(
            release_declaration(root, &[(CORE, cli)], component),
            [format!("{CORE}: incorrect distribution eligibility")]
        );
        assert_eq!(
            release_declaration(
                &root.replace("inherits = \"release\"", "inherits = \"dev\""),
                &manifests,
                component
            ),
            ["dist profile must inherit release"]
        );
        for changed in [
            root.replace("version = \"1.2.3-rc.1\"", ""),
            root.replace(
                "repository = \"https://github.com/c5xlabs/winter-workspace\"",
                "",
            ),
            root.replace("publish = false", "publish = true"),
        ] {
            assert_eq!(
                release_declaration(&changed, &manifests, component),
                ["workspace package metadata is invalid"]
            );
        }
        for field in [
            "role = \"workspace\"",
            "version = \"1\"",
            "target = \"x\"",
            "executables = []",
        ] {
            assert!(
                !release_declaration(root, &manifests, &format!("{component}{field}\n")).is_empty()
            );
        }
        assert!(
            !release_declaration(
                root,
                &[(
                    CLI,
                    &cli.replace("repository.workspace = true", "repository = \"wrong\"")
                )],
                component
            )
            .is_empty()
        );
        assert!(!release_declaration(root, &[(CORE, cli)], component).is_empty());
        assert!(
            !release_declaration(
                &root.replace("publish = false", "publish = true"),
                &manifests,
                component
            )
            .is_empty()
        );
        assert!(
            !release_declaration(
                root,
                &manifests,
                "handoff = 2\nexecutable = \"winter-workspace\"\n"
            )
            .is_empty()
        );
    }

    fn package(name: &str, publishable: bool, edges: &[(&str, EdgeKind)]) -> Package {
        Package {
            name: name.to_owned(),
            publishable,
            edges: edges
                .iter()
                .map(|(to, kind)| Edge {
                    to: (*to).to_owned(),
                    kind: *kind,
                })
                .collect(),
        }
    }

    /// The workspace with every edge the layout allows.
    fn layout() -> Vec<Package> {
        vec![
            package(
                CLI,
                false,
                &[(CORE, EdgeKind::Normal), (TEST_SUPPORT, EdgeKind::Dev)],
            ),
            package(CORE, false, &[(TEST_SUPPORT, EdgeKind::Dev)]),
            package(DEV, false, &[(TEST_SUPPORT, EdgeKind::Normal)]),
            package(TEST_SUPPORT, false, &[]),
        ]
    }

    fn rendered(violations: &[Violation]) -> Vec<String> {
        violations.iter().map(Violation::to_string).collect()
    }

    const WORKFLOW: &str = "\
name: check
on: [push, pull_request]
jobs:
  gate:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
      - run: rustup toolchain install          # reads rust-toolchain.toml
      - run: cargo fetch --locked
      - run: python3 scripts/check-cli.py --fetch
      - run: cargo dev gate full
      - run: cargo dev notes check
  notices:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - run: rustup toolchain install
      - run: cargo fetch --locked
      - run: ./scripts/bootstrap-tools.sh
      - run: cargo dev notices check
  notes-owed:
    if: ${{ github.event_name == 'pull_request' }}
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          fetch-depth: 0
          persist-credentials: false
      - run: rustup toolchain install
      - run: cargo fetch --locked
      - run: cargo dev notes owed \"$BASE\" \"$HEAD\"
        env:
          BASE: ${{ github.event.pull_request.base.sha }}
          HEAD: ${{ github.event.pull_request.head.sha }}
  dist:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - run: rustup toolchain install
      - run: sudo apt-get install --yes --no-install-recommends musl-tools
      - run: cargo fetch --locked
      - run: ./scripts/bootstrap-tools.sh
      - run: cargo dev dist check
      - run: cargo dev dist build
      - run: cargo dev dist smoke
  format:
    runs-on: ubuntu-24.04
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - run: ./scripts/bootstrap-tools.sh
      - run: .tools/bin/dprint check
  macos:
    runs-on: macos-15
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - run: brew install tmux
      - run: rustup toolchain install
      - run: cargo fetch --locked
      - run: cargo test --locked -p winter-workspace-core --lib --test service_tmux_real_macos -- libproc services::tmux::versioned macos
";

    #[test]
    fn the_layout_with_every_allowed_edge_passes_the_package_rules() {
        let packages = layout();

        assert_eq!(member_set(&packages), []);
        assert_eq!(edges(&packages), []);
        assert_eq!(unpublished(&packages), []);
    }

    #[test]
    fn a_fifth_member_is_named() {
        let mut packages = layout();
        packages.push(package("winter-workspace-extra", true, &[]));

        let violations = member_set(&packages);

        assert_eq!(
            violations,
            [Violation::UnlistedMember {
                package: "winter-workspace-extra".to_owned()
            }]
        );
        assert!(rendered(&violations)[0].contains("winter-workspace-extra"));
    }

    #[test]
    fn a_missing_member_is_named() {
        let mut packages = layout();
        packages.retain(|package| package.name != DEV);

        assert_eq!(
            member_set(&packages),
            [Violation::MissingMember {
                package: DEV.to_owned()
            }]
        );
    }

    #[test]
    fn a_normal_edge_from_the_library_to_test_support_is_named() {
        let mut packages = layout();
        packages[1].edges = vec![Edge {
            to: TEST_SUPPORT.to_owned(),
            kind: EdgeKind::Normal,
        }];

        let violations = edges(&packages);

        assert_eq!(
            violations,
            [Violation::UnlistedEdge {
                from: CORE.to_owned(),
                to: TEST_SUPPORT.to_owned(),
                kind: EdgeKind::Normal,
            }]
        );
        assert_eq!(
            rendered(&violations),
            [
                "`winter-workspace-core` may not depend on `winter-workspace-test-support` (normal dependency)"
            ]
        );
    }

    #[test]
    fn an_edge_to_a_package_outside_the_layout_is_named() {
        let mut packages = layout();
        packages[0].edges.push(Edge {
            to: "winter-workspace-extra".to_owned(),
            kind: EdgeKind::Normal,
        });

        assert_eq!(
            edges(&packages),
            [Violation::UnlistedEdge {
                from: CLI.to_owned(),
                to: "winter-workspace-extra".to_owned(),
                kind: EdgeKind::Normal,
            }]
        );
    }

    #[test]
    fn a_build_edge_is_named_even_between_packages_that_may_depend_otherwise() {
        let mut packages = layout();
        packages[0].edges.push(Edge {
            to: CORE.to_owned(),
            kind: EdgeKind::Build,
        });

        let violations = edges(&packages);

        assert_eq!(
            violations,
            [Violation::BuildEdge {
                from: CLI.to_owned(),
                to: CORE.to_owned(),
            }]
        );
        let message = &rendered(&violations)[0];
        assert!(message.contains("`winter-workspace` build-depends on `winter-workspace-core`"));
    }

    #[test]
    fn a_publishable_support_package_is_named() {
        let mut packages = layout();
        packages[3].publishable = true;

        let violations = unpublished(&packages);

        assert_eq!(
            violations,
            [Violation::Publishable {
                package: TEST_SUPPORT.to_owned()
            }]
        );
        assert!(rendered(&violations)[0].contains(TEST_SUPPORT));
    }

    #[test]
    fn every_package_must_be_private() {
        for index in 0..4 {
            let mut packages = layout();
            packages[index].publishable = true;
            assert_eq!(unpublished(&packages).len(), 1);
        }
    }

    #[test]
    fn workspace_packages_reads_members_edges_kinds_and_publish_from_cargo_metadata() {
        let dependency = |name: &str, kind: &str, path: &str| {
            format!(
                r#"{{"name":"{name}","source":null,"req":"*","kind":{kind},"rename":null,"optional":false,
                    "uses_default_features":true,"features":[],"target":null{path}}}"#
            )
        };
        let member = |name: &str, publish: &str, dependencies: &[String]| {
            format!(
                r#"{{"name":"{name}","version":"0.1.0","id":"path+file:///w/{name}#0.1.0","source":null,
                    "dependencies":[{}],"targets":[],"features":{{}},"manifest_path":"/w/{name}/Cargo.toml",
                    "publish":{publish},"edition":"2024"}}"#,
                dependencies.join(",")
            )
        };
        let local = r#","path":"/w/x""#;
        let json = format!(
            r#"{{"packages":[{},{},{}],
                "workspace_members":["path+file:///w/a#0.1.0","path+file:///w/b#0.1.0","path+file:///w/c#0.1.0"],
                "resolve":null,"target_directory":"/w/target","version":1,"workspace_root":"/w"}}"#,
            member(
                "a",
                "null",
                &[
                    dependency("b", "null", local),
                    dependency("c", r#""dev""#, local),
                    dependency("c", r#""build""#, local),
                    dependency("third-party", "null", ""),
                ]
            ),
            member("b", "[]", &[]),
            member("c", r#"["a-registry"]"#, &[]),
        );
        let metadata = cargo_metadata::MetadataCommand::parse(json).unwrap();

        assert_eq!(
            workspace_packages(&metadata),
            [
                package(
                    "a",
                    true,
                    &[
                        ("b", EdgeKind::Normal),
                        ("c", EdgeKind::Dev),
                        ("c", EdgeKind::Build)
                    ]
                ),
                package("b", false, &[]),
                package("c", true, &[]),
            ]
        );
    }

    #[test]
    fn a_print_macro_in_a_library_source_is_named_with_file_and_line() {
        let source = "fn greet() {\n    println!(\"hello\");\n}\n";

        let violations = forbidden_tokens("crates/core/src/greet.rs", source);

        assert_eq!(
            violations,
            [Violation::ForbiddenToken {
                file: "crates/core/src/greet.rs".to_owned(),
                line: 2,
                token: "println!",
            }]
        );
        assert_eq!(
            rendered(&violations),
            ["crates/core/src/greet.rs:2: `println!` is forbidden in the library"]
        );
    }

    #[test]
    fn an_environment_read_in_a_library_source_is_named() {
        let source = "\n\nlet home = std::env::var(\"HOME\");\n";

        assert_eq!(
            forbidden_tokens("crates/core/src/home.rs", source),
            [Violation::ForbiddenToken {
                file: "crates/core/src/home.rs".to_owned(),
                line: 3,
                token: "std::env::var",
            }]
        );
    }

    #[test]
    fn the_file_system_in_a_library_source_other_than_the_file_port_is_named() {
        let source = "use std::fs;\n";

        assert_eq!(
            forbidden_tokens("crates/core/src/config.rs", source),
            [Violation::ForbiddenToken {
                file: "crates/core/src/config.rs".to_owned(),
                line: 1,
                token: "std::fs",
            }]
        );
        assert_eq!(
            forbidden_tokens("crates/core/src/config/files.rs", source).len(),
            1,
            "only the file port itself is exempt, not a file that shares its name"
        );
    }

    #[test]
    fn the_file_system_in_the_file_port_is_allowed() {
        let source = "use std::fs;\nfn read() { let _ = std::fs::read(\"x\"); }\n";

        assert_eq!(forbidden_tokens("crates/core/src/files.rs", source), []);
    }

    #[test]
    fn the_file_port_is_held_to_every_other_token() {
        let source = "use std::fs;\nfn read() { eprintln!(\"reading\"); }\n";

        assert_eq!(
            forbidden_tokens("crates/core/src/files.rs", source),
            [Violation::ForbiddenToken {
                file: "crates/core/src/files.rs".to_owned(),
                line: 2,
                token: "eprintln!",
            }]
        );
    }

    #[test]
    fn the_start_of_a_process_in_a_library_source_other_than_the_program_port_is_named() {
        let source = "use std::io;\nfn run() { let _ = std::process::Command::new(\"git\"); }\n";

        for file in [
            "crates/core/src/locations.rs",
            "crates/core/src/files.rs",
            "crates/core/src/locations/programs.rs",
        ] {
            assert_eq!(
                forbidden_tokens(file, source),
                [Violation::ForbiddenToken {
                    file: file.to_owned(),
                    line: 2,
                    token: "process::Command",
                }]
            );
        }
        assert_eq!(
            forbidden_tokens("crates/core/src/git.rs", "use process::Command;\n").len(),
            1,
            "the name is found however it is reached"
        );
    }

    #[test]
    fn the_foreground_transfer_is_named_in_every_library_source_the_program_port_included() {
        for file in [
            "crates/core/src/dashboard/terminal.rs",
            "crates/core/src/programs.rs",
        ] {
            for token in ["tcsetpgrp", "tcgetpgrp"] {
                let source = format!("fn claim() {{ let _ = {token}(fd, pgrp); }}\n");

                assert_eq!(
                    forbidden_tokens(file, &source),
                    [Violation::ForbiddenToken {
                        file: file.to_owned(),
                        line: 1,
                        token,
                    }]
                );
            }
        }
    }

    #[test]
    fn a_child_started_waited_on_or_signalled_in_a_binary_source_is_named() {
        let file = "crates/cli/src/terminal.rs";
        for token in BINARY_SPAWN_TOKENS {
            let source = format!("fn go() {{\n    let _ = {token}(1);\n}}\n");

            assert_eq!(
                binary_spawn_tokens(file, &source),
                [Violation::BinarySpawnToken {
                    file: file.to_owned(),
                    line: 2,
                    token,
                }],
                "{token}"
            );
        }
        assert_eq!(
            binary_spawn_tokens(file, "use std::process::Command;\n").len(),
            1
        );
        assert_eq!(
            rendered(&binary_spawn_tokens(file, "let _ = libc::waitpid(1);\n")),
            [
                "crates/cli/src/terminal.rs:1: `libc::waitpid` is forbidden in the binary; only the program port starts, waits on, or signals a child"
            ]
        );
    }

    #[test]
    fn a_signal_to_the_process_itself_and_a_test_module_of_the_binary_are_judged_as_written() {
        let own = "let _ = libc::raise(libc::SIGINT);\n";

        assert_eq!(binary_spawn_tokens("crates/cli/src/interrupt.rs", own), []);
        let in_test = "#[cfg(test)]\nmod tests {\n    fn spawn() { let _ = process::Command::new(\"x\"); }\n}\n";
        assert_eq!(
            binary_spawn_tokens("crates/cli/src/main.rs", in_test).len(),
            1
        );
    }

    #[test]
    fn the_start_of_a_process_in_the_program_port_is_allowed() {
        let source = "fn run() { let _ = std::process::Command::new(\"git\"); }\n";

        assert_eq!(forbidden_tokens("crates/core/src/programs.rs", source), []);
    }

    #[test]
    fn the_program_port_is_held_to_every_other_token_the_file_system_included() {
        let source =
            "use std::process::Command;\nfn find() { let _ = std::fs::metadata(\"git\"); }\n";

        assert_eq!(
            forbidden_tokens("crates/core/src/programs.rs", source),
            [Violation::ForbiddenToken {
                file: "crates/core/src/programs.rs".to_owned(),
                line: 2,
                token: "std::fs",
            }]
        );
    }

    #[test]
    fn the_random_draw_is_allowed_in_the_program_port_and_the_skill_projection_and_nowhere_else() {
        let source = "fn draw() -> u64 { fastrand::u64(..) }\n";

        for file in [
            "crates/core/src/programs.rs",
            "crates/core/src/harness/skills.rs",
        ] {
            assert_eq!(forbidden_tokens(file, source), [], "{file}");
        }
        assert_eq!(
            forbidden_tokens("crates/core/src/harness/agents.rs", source),
            [Violation::ForbiddenToken {
                file: "crates/core/src/harness/agents.rs".to_owned(),
                line: 1,
                token: "fastrand",
            }]
        );
    }

    #[test]
    fn a_sleep_outside_the_program_port_is_reported_and_inside_it_is_allowed() {
        let source = "fn wait() { std::thread::sleep(d); }\n";

        assert_eq!(
            forbidden_tokens("crates/core/src/git.rs", source),
            [Violation::ForbiddenToken {
                file: "crates/core/src/git.rs".to_owned(),
                line: 1,
                token: "thread::sleep",
            }]
        );
        assert_eq!(forbidden_tokens("crates/core/src/programs.rs", source), []);
    }

    #[test]
    fn the_process_id_the_file_port_reads_is_no_start_of_a_process() {
        let source = "fn name() -> String { format!(\".{}.tmp\", std::process::id()) }\n";

        assert_eq!(forbidden_tokens("crates/core/src/files.rs", source), []);
    }

    #[test]
    fn a_token_inside_a_test_module_of_the_library_is_reported() {
        let source = "\
pub fn answer() -> u8 {
    42
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_answers() {
        dbg!(super::answer());
    }
}
";

        assert_eq!(
            forbidden_tokens("crates/core/src/answer.rs", source),
            [Violation::ForbiddenToken {
                file: "crates/core/src/answer.rs".to_owned(),
                line: 9,
                token: "dbg!",
            }]
        );
    }

    #[test]
    fn every_forbidden_token_is_found() {
        for token in FORBIDDEN_TOKENS
            .into_iter()
            .chain(PORT_TOKENS.map(|(token, _)| token))
        {
            let source = format!("let _ = {token};\n");

            let found: Vec<&str> = forbidden_tokens("crates/core/src/any.rs", &source)
                .into_iter()
                .map(|violation| match violation {
                    Violation::ForbiddenToken { token, .. } => token,
                    other => panic!("{other:?}"),
                })
                .collect();

            assert!(found.contains(&token), "{token}: {found:?}");
        }
    }

    #[test]
    fn overlapping_tokens_are_reported_once_and_separate_ones_on_a_line_are_each_reported() {
        let source = "std::io::stdout().flush(); std::process::exit(std::env::vars().count());\n";

        let tokens: Vec<&str> = forbidden_tokens("crates/core/src/any.rs", source)
            .into_iter()
            .map(|violation| match violation {
                Violation::ForbiddenToken { token, .. } => token,
                other => panic!("{other:?}"),
            })
            .collect();

        assert_eq!(
            tokens,
            ["std::io::stdout", "std::process::exit", "std::env::vars"]
        );
    }

    #[test]
    fn a_source_without_a_forbidden_token_passes() {
        let source =
            "use std::io::Write;\nfn write(out: &mut dyn Write) { let _ = writeln!(out); }\n";

        assert_eq!(forbidden_tokens("crates/core/src/write.rs", source), []);
    }

    const COMMAND_FILE: &str = "crates/core/src/commands/repo/add.rs";

    #[test]
    fn the_names_no_command_file_may_hold_are_these_fifty() {
        assert_eq!(
            COMMAND_FILE_NAMES,
            [
                "ReadFiles",
                "WriteFiles",
                "OsFiles",
                "ScratchFiles",
                "LogFiles",
                "RunPrograms",
                "OsPrograms",
                "ServiceProvider",
                "ProviderHost",
                "services::provider",
                "services::host",
                "workspace_root",
                "workspace_files",
                "config_file",
                "config_load",
                "config_lock",
                "config_merge",
                "config_model",
                "config_edit",
                "state_registry",
                "environments",
                "drift",
                "workspace_exclude",
                "git::",
                "checkout::",
                "env_selection",
                "worktree::",
                "nested::",
                "fan_out",
                "integration",
                "load_select",
                "scope_env::resolve",
                "scope_env::lookup",
                "provision::plan",
                "provision::execute",
                "provision::services",
                "provision::preview",
                "provision::teardown",
                "lint::ignore",
                "lint::scopes",
                "lint::builtin",
                "hooks::",
                "scripts::",
                "toml::",
                "toml_edit",
                "writeln!",
                "write!(",
                "to_writer",
                "InternalError",
                "Backtrace",
            ]
        );
    }

    #[test]
    fn provider_internals_in_commands_are_named_with_file_line_and_name() {
        let source = "\
use crate::ServiceProvider;
use crate::ProviderHost;
use crate::services::provider::Target;
use crate::services::host::Signal;
";

        let expected = [
            (1, "ServiceProvider"),
            (2, "ProviderHost"),
            (3, "services::provider"),
            (4, "services::host"),
        ]
        .map(|(line, name)| Violation::CommandFileName {
            file: COMMAND_FILE.to_owned(),
            line,
            name,
        });

        assert_eq!(command_file_names(COMMAND_FILE, source), expected);
    }

    #[test]
    fn command_files_cannot_dispatch_hooks_or_call_scripts() {
        for (source, name, line) in [
            ("fn run() {\n    hooks::dispatch();\n}\n", "hooks::", 2),
            (
                "use crate::scripts::ScriptCall;\nfn run() {}\n",
                "scripts::",
                1,
            ),
        ] {
            assert_eq!(
                command_file_names(COMMAND_FILE, source),
                [Violation::CommandFileName {
                    file: COMMAND_FILE.to_owned(),
                    line,
                    name,
                }]
            );
        }
    }

    #[test]
    fn service_domain_entries_are_not_provider_internals() {
        let source = "\
services::service_up();
services::service_down();
services::service_status();
services::service_catalog();
services::dispatch();
";

        assert_eq!(command_file_names(COMMAND_FILE, source), []);
    }

    #[test]
    fn a_command_file_that_names_fan_out_or_integration_is_named_with_file_line_and_name() {
        let source = "use crate::fan_out::fan_out;\nuse crate::integration::integrate;\n";

        assert_eq!(
            command_file_names(COMMAND_FILE, source),
            [
                Violation::CommandFileName {
                    file: COMMAND_FILE.to_owned(),
                    line: 1,
                    name: "fan_out",
                },
                Violation::CommandFileName {
                    file: COMMAND_FILE.to_owned(),
                    line: 2,
                    name: "integration",
                },
            ]
        );
    }

    #[test]
    fn each_listed_name_in_a_command_file_is_named_with_file_line_and_name() {
        for name in COMMAND_FILE_NAMES {
            let source = format!("fn run() {{\n    let _ = {name};\n}}\n");

            let violations = command_file_names(COMMAND_FILE, &source);

            assert_eq!(
                violations,
                [Violation::CommandFileName {
                    file: COMMAND_FILE.to_owned(),
                    line: 2,
                    name,
                }]
            );
            assert_eq!(
                rendered(&violations),
                [format!(
                    "{COMMAND_FILE}:2: `{name}` is not named in a command file; it belongs to a domain module"
                )]
            );
        }
    }

    #[test]
    fn a_command_file_that_names_environment_selection_or_a_worktree_item_is_reported() {
        let source = "\
use crate::env_selection::reach;
fn run() {
    worktree::run();
}
";

        assert_eq!(
            rendered(&command_file_names(COMMAND_FILE, source)),
            [
                format!(
                    "{COMMAND_FILE}:1: `env_selection` is not named in a command file; it belongs to a domain module"
                ),
                format!(
                    "{COMMAND_FILE}:3: `worktree::` is not named in a command file; it belongs to a domain module"
                ),
            ]
        );
    }

    #[test]
    fn a_command_file_that_names_a_nested_workspace_item_is_reported() {
        let source = "fn run() {\n    nested::run();\n}\n";

        assert_eq!(
            rendered(&command_file_names(COMMAND_FILE, source)),
            [format!(
                "{COMMAND_FILE}:2: `nested::` is not named in a command file; it belongs to a domain module"
            )]
        );
    }

    #[test]
    fn a_listed_name_in_a_library_source_that_is_no_command_file_is_not_named() {
        for name in COMMAND_FILE_NAMES {
            let source = format!("fn run() {{\n    let _ = {name};\n}}\n");

            for file in [
                "crates/core/src/parse.rs",
                "crates/core/src/commands.rs",
                "crates/dev/src/commands/add.rs",
            ] {
                assert_eq!(command_file_names(file, &source), [], "{name} in {file}");
            }
        }
    }

    #[test]
    fn a_listed_name_inside_a_test_module_and_one_inside_a_comment_are_both_reported() {
        let source = "\
// The entry reads through ReadFiles.
fn run() {}

#[cfg(test)]
mod tests {
    use crate::config_edit::RepositoryKind;
}
";

        assert_eq!(
            command_file_names(COMMAND_FILE, source),
            [
                Violation::CommandFileName {
                    file: COMMAND_FILE.to_owned(),
                    line: 1,
                    name: "ReadFiles",
                },
                Violation::CommandFileName {
                    file: COMMAND_FILE.to_owned(),
                    line: 6,
                    name: "config_edit",
                },
            ]
        );
    }

    #[test]
    fn a_line_gives_one_violation_for_each_listed_name_it_holds() {
        let source = "use crate::files::{ReadFiles, WriteFiles}; fn f(a: &dyn ReadFiles) {}\n";

        let names: Vec<&str> = command_file_names(COMMAND_FILE, source)
            .into_iter()
            .map(|violation| match violation {
                Violation::CommandFileName { name, .. } => name,
                other => panic!("{other:?}"),
            })
            .collect();

        assert_eq!(names, ["ReadFiles", "WriteFiles"]);
    }

    #[test]
    fn a_command_file_that_names_what_a_command_file_holds_passes() {
        let source = "\
use crate::context::Context;
use crate::env_index::{IndexAnswer, IndexSource};
use crate::output;
use crate::registry::Registration;
use crate::termination::{ParseFault, Termination, UsageError};

fn run(cx: &mut Context<'_>) -> Termination {
    output::line(cx.out, \"done\")
}
";

        assert_eq!(command_file_names(COMMAND_FILE, source), []);
    }

    const TOPIC_FILE: &str = "crates/core/src/topics.rs";

    #[test]
    fn a_topic_file_that_names_the_file_port_is_reported_with_file_line_and_name() {
        let source = "fn eager() {\n    let _ = OsFiles;\n}\n";

        let violations = topic_file_names(TOPIC_FILE, source);

        assert_eq!(
            violations,
            [Violation::TopicFileName {
                file: TOPIC_FILE.to_owned(),
                line: 2,
                name: "OsFiles",
            }]
        );
        assert_eq!(
            rendered(&violations),
            [format!(
                "{TOPIC_FILE}:2: `OsFiles` is not named in a topic file; the topics are embedded and read nothing at run time"
            )]
        );
    }

    #[test]
    fn a_topic_file_that_names_the_temporary_directory_is_reported_as_environment_access() {
        let source = "let _ = std::env::temp_dir();\n";

        let names: Vec<&str> = topic_file_names(TOPIC_FILE, source)
            .into_iter()
            .map(|violation| match violation {
                Violation::TopicFileName { name, .. } => name,
                other => panic!("{other:?}"),
            })
            .collect();

        assert_eq!(names, ["std::env"]);
    }

    #[test]
    fn the_context_command_file_that_names_the_temporary_directory_is_reported() {
        let file = "crates/core/src/commands/context.rs";
        let source = "let _ = std::env::temp_dir();\n";

        let names: Vec<&str> = topic_file_names(file, source)
            .into_iter()
            .map(|violation| match violation {
                Violation::TopicFileName { name, .. } => name,
                other => panic!("{other:?}"),
            })
            .collect();

        assert_eq!(names, ["std::env"]);
        assert!(command_file_names(file, source).is_empty());
    }

    #[test]
    fn a_topic_file_that_names_the_file_system_is_reported() {
        assert_eq!(topic_file_names(TOPIC_FILE, "use std::fs;\n").len(), 1);
    }

    #[test]
    fn every_command_file_name_is_refused_in_a_topic_file() {
        for name in COMMAND_FILE_NAMES {
            let source = format!("let _ = {name};\n");

            assert!(!topic_file_names(TOPIC_FILE, &source).is_empty(), "{name}");
        }
    }

    #[test]
    fn a_file_that_is_no_topic_file_may_name_them() {
        let source = "let _ = OsFiles; std::env::temp_dir();\n";

        assert_eq!(topic_file_names("crates/core/src/files.rs", source), []);
    }

    #[test]
    fn a_topic_file_that_names_none_of_them_passes() {
        let source = "pub fn eager_text() -> &'static str {\n    SAFETY.text\n}\n";

        assert_eq!(topic_file_names(TOPIC_FILE, source), []);
    }

    #[test]
    fn a_mod_file_is_named() {
        let violations = module_file("crates/core/src/config/mod.rs");

        assert_eq!(
            violations,
            [Violation::ModFile {
                file: "crates/core/src/config/mod.rs".to_owned()
            }]
        );
        assert!(rendered(&violations)[0].starts_with("crates/core/src/config/mod.rs: "));
    }

    #[test]
    fn a_module_named_after_itself_passes() {
        assert_eq!(module_file("crates/core/src/config.rs"), []);
        assert_eq!(module_file("crates/core/src/config/model.rs"), []);
        assert_eq!(module_file("crates/core/src/commands/remod.rs"), []);
    }

    #[test]
    fn the_expected_workflow_passes() {
        assert_eq!(workflow(WORKFLOW), []);
    }

    #[test]
    fn an_extra_run_line_is_named() {
        let text = format!("{WORKFLOW}      - run: cargo publish   # never\n");

        let violations = workflow(&text);

        assert_eq!(
            violations,
            [Violation::WorkflowLine {
                key: "run:",
                line: 68,
                found: "cargo publish".to_owned(),
                expected: None,
            }]
        );
        assert_eq!(
            rendered(&violations),
            ["workflow line 68: `run: cargo publish` where no further `run:` line is expected"]
        );
    }

    #[test]
    fn a_changed_and_a_missing_run_line_are_named() {
        let text = WORKFLOW
            .replace("cargo dev gate full", "cargo dev gate slice")
            .replace(
                "      - run: cargo test --locked -p winter-workspace-core --lib --test service_tmux_real_macos -- libproc services::tmux::versioned macos\n",
                "",
            );

        assert_eq!(
            workflow_lines(&text, "run:", &WORKFLOW_RUNS),
            [
                Violation::WorkflowLine {
                    key: "run:",
                    line: 11,
                    found: "cargo dev gate slice".to_owned(),
                    expected: Some("cargo dev gate full"),
                },
                Violation::MissingWorkflowLine {
                    key: "run:",
                    expected: "cargo test --locked -p winter-workspace-core --lib --test service_tmux_real_macos -- libproc services::tmux::versioned macos",
                },
            ]
        );
    }

    #[test]
    fn a_uses_line_that_names_a_tag_is_named() {
        let text = WORKFLOW.replacen(
            "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1",
            "actions/checkout@v7",
            1,
        );

        let violations = workflow(&text);

        assert_eq!(
            violations,
            [Violation::WorkflowLine {
                key: "uses:",
                line: 7,
                found: "actions/checkout@v7".to_owned(),
                expected: Some("actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"),
            }]
        );
        assert!(rendered(&violations)[0].contains("`uses: actions/checkout@v7`"));
    }

    #[test]
    fn a_third_uses_line_is_named() {
        let text = format!("{WORKFLOW}      - uses: actions/cache@v5\n");

        assert_eq!(
            workflow(&text),
            [Violation::WorkflowLine {
                key: "uses:",
                line: 68,
                found: "actions/cache@v5".to_owned(),
                expected: None,
            }]
        );
    }

    #[test]
    fn a_workflow_without_a_uses_line_names_the_one_it_lacks() {
        let text: String = WORKFLOW
            .lines()
            .filter(|line| !line.contains("uses:"))
            .map(|line| format!("{line}\n"))
            .collect();

        assert_eq!(
            workflow(&text),
            WORKFLOW_USES.map(|expected| Violation::MissingWorkflowLine {
                key: "uses:",
                expected,
            })
        );
    }

    #[test]
    fn a_key_line_is_read_with_or_without_the_list_dash() {
        let text = "\
steps:
  - name: checkout
    uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
  - name: toolchain
    run: rustup toolchain install
  - run: cargo fetch --locked
  - run: python3 scripts/check-cli.py --fetch
  - run: cargo dev gate full
  - run: cargo dev notes check
  - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1
  - run: rustup toolchain install
  - run: cargo fetch --locked
  - run: ./scripts/bootstrap-tools.sh
  - name: notices
    run: cargo dev notices check
";

        assert_eq!(workflow_lines(text, "run:", &WORKFLOW_RUNS[..9]), []);
        assert_eq!(workflow_lines(text, "uses:", &WORKFLOW_USES[..2]), []);
    }

    fn range_violations(text: &str) -> Vec<String> {
        rendered(&workflow_range(text))
    }

    #[test]
    fn only_the_pull_request_job_supplies_the_range() {
        assert_eq!(range_violations(WORKFLOW), Vec::<String>::new());

        for (from, to) in [
            (
                "      - run: cargo dev notes check\n",
                "      - run: cargo dev notes check\n        env:\n          BASE: ${{ github.event.pull_request.base.sha }}\n",
            ),
            (
                "      - run: cargo dev notes check\n",
                "      - run: cargo dev notes owed a b\n",
            ),
        ] {
            assert_eq!(
                range_violations(&WORKFLOW.replacen(from, to, 1)),
                [
                    "workflow job `gate` supplies the pull-request range; only the `notes-owed` job may"
                ],
            );
        }
    }

    #[test]
    fn the_range_job_runs_on_pull_requests_with_the_whole_history_and_both_revisions() {
        for (from, rule) in [
            (
                "    if: ${{ github.event_name == 'pull_request' }}\n",
                "does not run only on a pull request",
            ),
            (
                "          fetch-depth: 0\n",
                "does not fetch the whole history",
            ),
            (
                "          BASE: ${{ github.event.pull_request.base.sha }}\n",
                "does not take BASE from the pull request's base commit",
            ),
            (
                "          HEAD: ${{ github.event.pull_request.head.sha }}\n",
                "does not take HEAD from the pull request's head commit",
            ),
        ] {
            assert_eq!(
                range_violations(&WORKFLOW.replacen(from, "", 1)),
                [format!("workflow job `notes-owed` {rule}")],
            );
        }
        let pushes = WORKFLOW.replace("github.event_name == 'pull_request'", "true");
        assert_eq!(range_violations(&pushes).len(), 1);
    }

    #[test]
    fn a_workflow_without_the_range_job_is_named() {
        let text = WORKFLOW.replace("cargo dev notes owed", "cargo dev notes check");

        assert_eq!(
            range_violations(&text),
            ["the workflow has no `notes-owed` job that runs `cargo dev notes owed`"]
        );
    }

    #[test]
    fn the_expected_aliases_pass() {
        let names = alias_names("[alias]\ndev = \"run\"\nscenarios = \"test\"\n").unwrap();

        assert_eq!(aliases(&names), []);
    }

    #[test]
    fn a_third_alias_is_named() {
        let config = "[alias]\ndev = \"run\"\nscenarios = \"test\"\nship = \"publish\"\n";

        let violations = aliases(&alias_names(config).unwrap());

        assert_eq!(
            violations,
            [Violation::UnlistedAlias {
                alias: "ship".to_owned()
            }]
        );
        assert!(rendered(&violations)[0].contains("`ship`"));
    }

    #[test]
    fn a_missing_alias_is_named() {
        let names = alias_names("[alias]\ndev = \"run\"\n").unwrap();

        assert_eq!(
            aliases(&names),
            [Violation::MissingAlias { alias: "scenarios" }]
        );
    }

    #[test]
    fn a_configuration_without_the_alias_table_defines_none() {
        let names = alias_names("[build]\njobs = 2\n").unwrap();

        assert!(names.is_empty());
        assert_eq!(
            aliases(&names),
            [
                Violation::MissingAlias { alias: "dev" },
                Violation::MissingAlias { alias: "scenarios" },
            ]
        );
    }

    #[test]
    fn a_configuration_that_is_not_toml_is_an_error() {
        assert!(alias_names("[alias\n").is_err());
    }

    fn documents(documents: &[(&str, &str)]) -> Vec<(String, String)> {
        documents
            .iter()
            .map(|(file, text)| ((*file).to_owned(), (*text).to_owned()))
            .collect()
    }

    /// A context tree in which every document is linked from the index that routes to it.
    fn context_tree() -> Vec<(String, String)> {
        documents(&[
            ("AGENTS.md", "Start at [the context](./context/index.md).\n"),
            (
                "context/index.md",
                "| [tooling](./tooling/index.md) | You run a gate. |\n",
            ),
            (
                "context/tooling/index.md",
                "| [development.md](./development.md) | You run a gate. |\n",
            ),
            ("context/tooling/development.md", "Run the gate.\n"),
        ])
    }

    fn files(files: &[&str]) -> BTreeSet<String> {
        files.iter().map(|file| (*file).to_owned()).collect()
    }

    const MATRIX: &str = "\
# Verifiability matrix

## Commands

| Method                | Command                                     | Proves       |
| --------------------- | ------------------------------------------- | ------------ |
| `workspace:unit-test` | `cargo test -p winter-workspace-core --lib` | A pure rule. |
| `workspace:slice-gate` | `cargo dev gate slice`                     | Mergeable.   |

A narrower run names one file with `--test <subject>`.

## Manual testing

### `workspace:manual-gates`

Runs in a scratch copy of the checkout.

**Setup.** Inject one fault with `cargo build`.

### `workspace:manual-registration`

**Success.** Each run ends as stated.

## Tools

| Tool             | Use                                           |
| ---------------- | --------------------------------------------- |
| `tool:format`    | `cargo dev fmt` rewrites formatting.          |
| `tool:keep-tree` | `WINTER_TEST_KEEP=1` on any test command.     |
";

    #[test]
    fn a_tree_whose_every_document_is_linked_from_its_index_passes() {
        assert_eq!(reachable(&context_tree()), []);
    }

    #[test]
    fn a_document_no_index_links_is_named() {
        let mut tree = context_tree();
        tree.push((
            "context/tooling/orphan.md".to_owned(),
            "Nobody routes here.\n".to_owned(),
        ));

        let violations = reachable(&tree);

        assert_eq!(
            violations,
            [Violation::Unlinked {
                file: "context/tooling/orphan.md".to_owned(),
                index: "context/tooling/index.md".to_owned(),
            }]
        );
        assert_eq!(
            rendered(&violations),
            ["context/tooling/orphan.md: not linked from context/tooling/index.md"]
        );
    }

    #[test]
    fn a_document_linked_only_from_another_index_is_named() {
        let mut tree = context_tree();
        tree[0]
            .1
            .push_str("[direct](./context/tooling/development.md)\n");
        tree[2].1 = "No row.\n".to_owned();

        assert_eq!(
            reachable(&tree),
            [Violation::Unlinked {
                file: "context/tooling/development.md".to_owned(),
                index: "context/tooling/index.md".to_owned(),
            }]
        );
    }

    #[test]
    fn an_area_index_the_tree_index_does_not_link_and_a_tree_index_the_entry_point_does_not_link_are_named()
     {
        let mut tree = context_tree();
        tree[0].1 = "No routing.\n".to_owned();
        tree[1].1 = "No areas.\n".to_owned();

        assert_eq!(
            reachable(&tree),
            [
                Violation::Unlinked {
                    file: "context/index.md".to_owned(),
                    index: "AGENTS.md".to_owned(),
                },
                Violation::Unlinked {
                    file: "context/tooling/index.md".to_owned(),
                    index: "context/index.md".to_owned(),
                },
            ]
        );
    }

    #[test]
    fn a_document_whose_directory_has_no_index_is_named() {
        let mut tree = context_tree();
        tree.push(("context/extra/notes.md".to_owned(), "Notes.\n".to_owned()));

        assert_eq!(
            reachable(&tree),
            [Violation::Unlinked {
                file: "context/extra/notes.md".to_owned(),
                index: "context/extra/index.md".to_owned(),
            }]
        );
    }

    #[test]
    fn a_link_inside_a_code_span_or_a_fenced_block_links_nothing() {
        let mut tree = context_tree();
        tree[2].1 = "`[development.md](./development.md)`\n\n```text\n[development.md](./development.md)\n```\n"
            .to_owned();

        assert_eq!(reachable(&tree).len(), 1);
    }

    #[test]
    fn the_documents_the_context_rules_read_are_the_entry_point_and_the_markdown_of_the_tree() {
        assert!(is_context_document("AGENTS.md"));
        assert!(is_context_document("context/index.md"));
        assert!(is_context_document("context/standards/rust.md"));
        assert!(!is_context_document("README.md"));
        assert!(!is_context_document("context/standards/example.rs"));
        assert!(!is_context_document("crates/core/context/index.md"));
    }

    #[test]
    fn a_link_to_a_missing_file_is_named_with_file_and_line() {
        let text =
            "# Tooling\n\nSee [the gates](./gates.md) and [development](./development.md#gates).\n";
        let present = files(&["context/tooling/index.md", "context/tooling/development.md"]);

        let violations = links_resolve("context/tooling/index.md", text, &present);

        assert_eq!(
            violations,
            [Violation::DeadLink {
                file: "context/tooling/index.md".to_owned(),
                line: 3,
                target: "./gates.md".to_owned(),
            }]
        );
        assert_eq!(
            rendered(&violations),
            ["context/tooling/index.md:3: the link to `./gates.md` names no file of the checkout"]
        );
    }

    #[test]
    fn links_resolve_against_the_directory_of_the_document() {
        let text =
            "[up](../index.md) [root](../../AGENTS.md) [source](../../crates/dev/src/lib.rs)\n";
        let present = files(&["context/index.md", "AGENTS.md", "crates/dev/src/lib.rs"]);

        assert_eq!(
            links_resolve("context/tooling/development.md", text, &present),
            []
        );
        assert_eq!(
            links_resolve("context/development.md", text, &present).len(),
            3
        );
    }

    #[test]
    fn a_link_that_leaves_the_repository_is_named() {
        let violations = links_resolve("AGENTS.md", "[out](../elsewhere.md)\n", &files(&[]));

        assert_eq!(
            violations,
            [Violation::DeadLink {
                file: "AGENTS.md".to_owned(),
                line: 1,
                target: "../elsewhere.md".to_owned(),
            }]
        );
    }

    #[test]
    fn a_link_to_another_site_or_to_a_place_in_the_document_is_not_checked() {
        let text = "[site](https://example.invalid/a.md) [mail](mailto:a@example.invalid) [here](#gates)\n";

        assert_eq!(links_resolve("AGENTS.md", text, &files(&[])), []);
    }

    #[test]
    fn the_lines_of_fenced_blocks_are_read_without_the_fences_and_blank_lines() {
        let text = "Bootstrap:\n\n```bash\ncargo fetch --locked\n\n  cargo dev gate slice\n```\n\nThen `cargo build`.\n\n~~~\ncargo dev fmt\n~~~\n";

        assert_eq!(
            fenced_lines(text),
            [
                (4, "cargo fetch --locked".to_owned()),
                (6, "cargo dev gate slice".to_owned()),
                (12, "cargo dev fmt".to_owned()),
            ]
        );
    }

    #[test]
    fn the_gate_commands_and_package_tests_are_documented_commands() {
        for command in [
            "cargo dev gate slice",
            "cargo dev gate full",
            "cargo dev notes check",
            "cargo dev fmt",
            "cargo dev notices",
            "cargo dev notices check",
            "cargo dev release check v0.1.0-rc.1",
            "cargo dev release verify v0.1.0-rc.1",
            "cargo dev release body v0.1.0-rc.1",
            "cargo dev notes cut 0.2.0",
            "cargo update --workspace --offline",
            "gh run list --repo paul-gross/winter --workflow check.yml --event push --commit 0123abc --json databaseId",
            r#"gh run view 42 --repo paul-gross/winter --json jobs --jq '.jobs[]|select(.name=="dist")|.conclusion'"#,
            "./scripts/bootstrap-tools.sh",
            "cargo dev bless",
            "cargo scenarios",
            "cargo scenarios some-filter",
            "cargo fetch --locked",
            "cargo test -p winter-workspace",
            "cargo test -p winter-workspace-core --lib",
            "cargo test -p winter-workspace-core --test '*'",
            "cargo test -p winter-workspace-dev",
            "cargo test -p winter-workspace-test-support --test tree",
        ] {
            let lines = [(1, command.to_owned())];

            assert_eq!(documented_commands("AGENTS.md", &lines), [], "{command}");
        }
    }

    #[test]
    fn a_command_that_is_no_gate_command_and_no_package_test_is_named() {
        for command in [
            "cargo build",
            "cargo test",
            "cargo test --workspace",
            "cargo test -p winter-workspace-extra",
            "cargo dev gate",
            "cargo dev bless env-index/alias-suggested",
            "cargo dev bless --all-missing",
            "cargo dev fmt --check",
            "cargo scenarios --list",
            "cargo fetch",
            "cargo dev notes cut",
            "cargo dev notes cut 0.2.0-rc.1",
            "cargo dev notes cut v0.2.0",
            "cargo update",
            "gh release create v0.2.0",
            "gh run list --repo paul-gross/winter --workflow check.yml --event pull_request --commit 0123abc --json databaseId",
            "gh run rerun 42",
            "git tag v0.2.0",
            "git push origin v0.2.0",
            "git status",
            "# a comment",
        ] {
            let lines = [(7, command.to_owned())];

            let violations = documented_commands("context/tooling/development.md", &lines);

            assert_eq!(
                violations,
                [Violation::UnknownCommand {
                    file: "context/tooling/development.md".to_owned(),
                    line: 7,
                    command: command.to_owned(),
                }],
                "{command}"
            );
            assert!(
                rendered(&violations)[0].starts_with("context/tooling/development.md:7: `"),
                "{command}"
            );
        }
    }

    #[test]
    fn the_matrix_commands_are_the_command_cells_and_the_cargo_spans_of_the_commands_and_tools_parts()
     {
        assert_eq!(
            matrix_commands(MATRIX),
            [
                (7, "cargo test -p winter-workspace-core --lib".to_owned()),
                (8, "cargo dev gate slice".to_owned()),
                (28, "cargo dev fmt".to_owned()),
            ]
        );
    }

    #[test]
    fn a_command_cell_that_holds_no_command_is_still_read_as_one() {
        let text = MATRIX.replace(
            "`cargo dev gate slice`                    ",
            "see the gates",
        );

        assert!(matrix_commands(&text).contains(&(8, "see the gates".to_owned())));
    }

    #[test]
    fn a_cargo_span_under_the_commands_table_is_read_and_one_of_the_manual_part_is_not() {
        let text = MATRIX.replace(
            "A narrower run names one file with `--test <subject>`.",
            "A narrower run is `cargo test --workspace`.",
        );

        let commands = matrix_commands(&text);

        assert!(commands.contains(&(10, "cargo test --workspace".to_owned())));
        assert!(!commands.iter().any(|(_, command)| command == "cargo build"));
    }

    #[test]
    fn the_matrix_ids_are_read_from_each_part() {
        assert_eq!(
            matrix_command_ids(MATRIX),
            ["workspace:unit-test", "workspace:slice-gate"]
        );
        assert_eq!(matrix_tool_ids(MATRIX), ["tool:format", "tool:keep-tree"]);

        let manual = matrix_manual_methods(MATRIX);
        let ids: Vec<&str> = manual.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(
            ids,
            ["workspace:manual-gates", "workspace:manual-registration"]
        );
        assert!(manual[0].1.contains("scratch copy"));
        assert!(manual[0].1.contains("**Setup.**"));
        assert!(!manual[0].1.contains("**Success.**"));
        assert!(manual[1].1.contains("**Success.**"));
    }

    #[test]
    fn a_matrix_without_a_part_has_nothing_in_it() {
        let text = "# Verifiability matrix\n\n## Commands\n\nNone.\n";

        assert!(matrix_commands(text).is_empty());
        assert!(matrix_command_ids(text).is_empty());
        assert!(matrix_manual_methods(text).is_empty());
        assert!(matrix_tool_ids(text).is_empty());
    }

    fn executable_literal_lines(file: &str, source: &str) -> Vec<usize> {
        executable_literals(file, source)
            .into_iter()
            .map(|violation| match violation {
                Violation::ExecutableLiteral { line, .. } => line,
                other => panic!("{other}"),
            })
            .collect()
    }

    #[test]
    fn the_executable_name_as_a_literal_is_reported_outside_its_allowed_lines() {
        let source = concat!(
            "// \"winter-workspace\" in a comment\n",
            "let d = Diagnostics { program: \"winter-workspace\" };\n",
            "let words = \"winter-workspace service\";\n",
            "#[cfg(test)]\n",
            "let d = Diagnostics { program: \"winter-workspace\" };\n",
        );

        assert_eq!(
            executable_literal_lines("crates/core/src/observe.rs", source),
            [2]
        );
        assert_eq!(
            executable_literal_lines("crates/cli/src/main.rs", source),
            [2]
        );
        assert_eq!(
            executable_literal_lines("crates/core/src/observe_tests.rs", source),
            Vec::<usize>::new()
        );
    }

    /// A source with test items early on and product code after each, every product line naming the executable.
    const AFTER_TESTS: &str = concat!(
        "#[cfg(test)]\n",
        "mod support;\n",
        "#[cfg(test)] mod inline;\n",
        "let a = \"winter-workspace\";\n",
        "#[cfg(test)]\n",
        "#[allow(dead_code)]\n",
        "mod tests {\n",
        "    const OPEN: char = '{';\n",
        "    const TEXT: &str = \"}\";\n",
        "    const RAW: &str = r#\"{ \"winter-workspace\" \"#;\n",
        "    // }\n",
        "    /* { */\n",
        "    fn f<'a>(x: &'a str) -> &'a str { let _ = \"winter-workspace\"; x }\n",
        "}\n",
        "let b = \"winter-workspace\";\n",
        "#[cfg(test)]\n",
        "fn helper() {\n",
        "    let _ = \"winter-workspace\";\n",
        "}\n",
        "let c = \"winter-workspace\";\n",
    );

    #[test]
    fn product_code_after_an_early_test_item_is_still_read() {
        assert_eq!(
            executable_literal_lines("crates/core/src/observe.rs", AFTER_TESTS),
            [4, 15, 20]
        );
        let lines: Vec<usize> = product_lines(AFTER_TESTS)
            .into_iter()
            .map(|(index, _)| index + 1)
            .collect();
        assert_eq!(lines, [4, 15, 20]);
    }

    #[test]
    fn a_program_name_after_an_early_test_module_is_reported() {
        let source = concat!(
            "#[cfg(test)]\n",
            "mod tests {\n",
            "    const S: &str = \"run `winter-workspace setup`\";\n",
            "}\n",
            "const T: &str = \"run `winter-workspace setup`\";\n",
        );

        assert_eq!(
            program_name_lines("crates/core/src/observe.rs", source),
            [5]
        );
    }

    #[test]
    fn the_executable_name_passes_on_its_allowed_lines_alone() {
        let constant = "pub const EXECUTABLE: &str = \"winter-workspace\";\n";

        assert_eq!(
            executable_literal_lines("crates/core/src/naming.rs", constant),
            Vec::<usize>::new()
        );
        assert_eq!(
            executable_literal_lines("crates/core/src/other.rs", constant),
            [1]
        );
        assert_eq!(
            executable_literal_lines(
                "crates/core/src/naming.rs",
                "pub const OTHER: &str = \"winter-workspace\";\n"
            ),
            [1]
        );
    }

    const COMMANDS: [&str; 5] = ["service", "env", "setup", "doctor", "status"];

    fn program_name_lines(file: &str, source: &str) -> Vec<usize> {
        program_names(file, source, &COMMANDS)
            .into_iter()
            .map(|violation| match violation {
                Violation::ProgramName { line, .. } => line,
                other => panic!("{other}"),
            })
            .collect()
    }

    fn launcher_command_lines(file: &str, source: &str) -> Vec<(usize, String)> {
        program_names(file, source, &COMMANDS)
            .into_iter()
            .map(|violation| match violation {
                Violation::LauncherCommand { line, command, .. } => (line, command),
                other => panic!("{other}"),
            })
            .collect()
    }

    #[test]
    fn a_workspace_command_named_by_the_launcher_in_a_topic_is_reported() {
        let topic = "Run `%program% service up`.\nRun `winter service up`.\n";
        assert_eq!(
            launcher_command_lines("crates/core/topics/x.md", topic),
            [(2, "service".to_owned())]
        );
    }

    #[test]
    fn a_workspace_command_named_by_the_launcher_in_a_message_is_reported() {
        let source = "\
const A: &str = \"run `winter env create <env>`\";
const B: &str = \"run `winter setup` first\";
format!(\"`winter doctor` then `winter status`\")
";
        assert_eq!(
            launcher_command_lines("crates/core/src/x.rs", source),
            [
                (1, "env".to_owned()),
                (2, "setup".to_owned()),
                (3, "doctor".to_owned())
            ]
        );
    }

    #[test]
    fn a_workspace_command_wrapped_after_the_launcher_is_reported() {
        let source = "const A: &str = \"then run `winter service \\\n    down {scope}` again\";\nconst B: &str = \"run `winter\\\n    service up`\";\n";
        assert_eq!(
            launcher_command_lines("crates/core/src/x.rs", source),
            [(1, "service".to_owned()), (3, "service".to_owned())]
        );
        let topic = "First run `winter\nservice up` there.\n";
        assert_eq!(
            launcher_command_lines("crates/core/topics/x.md", topic),
            [(1, "service".to_owned())]
        );
    }

    #[test]
    fn the_launcher_and_words_that_are_no_workspace_command_pass() {
        let topic = "\
Run `winter workspace` and `winter self update`.
Attach with `tmux -L winter attach`; winter runs neither.
The winter-service unit and acme-winter env.
";
        assert!(launcher_command_lines("crates/core/topics/x.md", topic).is_empty());
        assert!(
            launcher_command_lines("crates/core/src/x.rs", "// see `winter service up`\n")
                .is_empty()
        );
    }

    #[test]
    fn the_listed_launcher_spellings_pass() {
        let source = "        &[\"update-ref\", \"--stdin\", \"-z\", \"-m\", \"winter env reset\"].map(OsStr::new),\n";
        assert!(launcher_command_lines("crates/core/src/git/env_reset.rs", source).is_empty());
        assert_eq!(
            launcher_command_lines("crates/core/src/git/other.rs", source),
            [(1, "env".to_owned())]
        );
    }

    #[test]
    fn a_command_named_by_the_executable_in_a_topic_or_a_message_is_reported() {
        let topic = "Run `%program% setup`.\nRun `winter-workspace setup`.\nSee `winter-workspace env create <env>`.\n";
        assert_eq!(program_name_lines("crates/core/topics/x.md", topic), [2, 3]);

        let source = "const A: &str = \"run `winter-workspace fetch`\";\nconst B: &str = \"`winter-workspace --help`\";\n";
        assert_eq!(program_name_lines("crates/core/src/x.rs", source), [1, 2]);
    }

    #[test]
    fn the_program_ending_a_sentence_in_a_topic_is_reported() {
        let topic = "Run it with winter-workspace.\nThe `winter-workspace` executable.\nSee winter-workspace.md\n";
        assert_eq!(program_name_lines("crates/core/topics/x.md", topic), [1]);
    }

    #[test]
    fn a_command_wrapped_after_the_program_name_is_reported() {
        let topic =
            "First run `winter-workspace\nsetup` there.\nThe `winter-workspace`\nexecutable.\n";
        assert_eq!(program_name_lines("crates/core/topics/x.md", topic), [1]);

        let source = "const A: &str = \"run `winter-workspace \\\n    setup`\";\nconst B: &str = \"run winter-workspace\\\n    --help\";\n";
        assert_eq!(program_name_lines("crates/core/src/x.rs", source), [1, 3]);
    }

    #[test]
    fn a_format_placeholder_after_the_program_name_is_reported() {
        let source = "format!(\"run `winter-workspace {env}`\")\n";
        assert_eq!(program_name_lines("crates/core/src/x.rs", source), [1]);
    }

    #[test]
    fn a_command_named_by_the_launcher_form_is_reported() {
        let topic = "Run `winter workspace setup`.\nA winter workspace.\n";
        assert_eq!(program_name_lines("crates/core/topics/x.md", topic), [1]);

        let source = "const A: &str = \"run `winter workspace env create {env}`\";\npub const COMMITTED: &str = \"winter workspace\";\n";
        assert_eq!(program_name_lines("crates/core/src/x.rs", source), [1]);
    }

    #[test]
    fn identifiers_comments_tests_and_listed_child_commands_pass() {
        let source = "\
pub const SAFETY_BLOCK: &str = \"winter-workspace/safety\";
/// Starts `winter-workspace status --json` in the child.
const NAME: &str = \"the `winter-workspace` executable\";
#[cfg(test)]
const T: &str = \"run `winter-workspace setup`\";
";
        assert_eq!(
            program_name_lines("crates/core/src/x.rs", source),
            [0_usize; 0]
        );
        assert_eq!(
            program_name_lines("crates/core/src/x_tests.rs", "\"winter-workspace setup\"\n"),
            [0_usize; 0]
        );
        assert_eq!(
            program_name_lines(
                "crates/core/src/services/tmux/up.rs",
                "\"could not start `winter-workspace service status {pattern} --json`\"\n"
            ),
            [0_usize; 0]
        );
        assert_eq!(
            program_name_lines(
                "crates/core/src/other.rs",
                "const CHILD_INIT: &str = \"winter-workspace setup\";\n"
            ),
            [1]
        );
    }
}
