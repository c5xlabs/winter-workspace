//! The plugin inventory outside the dashboard: what `inspect plugins` lists and what `doctor` checks, read from the
//! registry the dashboard resolves at launch and worded as its inventory words it. Nothing here starts a program,
//! and no command is ever shown.

use crate::dashboard::text::one_line;
use serde_json::{Value, json};

use super::{
    GrantStatus, PluginAction, PluginLegacy, PluginObservation, PluginRegistry, PluginSource,
    SourceKind, SourceState,
};
use crate::checks::{CheckStatus, ProbeResult};
use crate::dashboard::plugin_manifest::{Mode, Scope};

/// The doctor source of the plugin rows.
const SOURCE: &str = "plugins";

fn scopes(scopes: &[Scope]) -> Vec<&'static str> {
    scopes.iter().map(|scope| scope.name()).collect()
}

pub(crate) fn mode(mode: Mode) -> &'static str {
    match mode {
        Mode::Background => "background",
        Mode::Terminal => "terminal",
    }
}

fn kind(source: &PluginSource) -> String {
    match (source.kind, &source.owner) {
        (SourceKind::Extension, owner) => {
            format!("extension {}", owner.as_deref().unwrap_or("?"))
        }
        (kind, _) => kind.name().to_owned(),
    }
}

fn id(source: &PluginSource) -> &str {
    source.id.as_deref().unwrap_or("(unknown id)")
}

/// The inventory as one JSON document.
pub(crate) fn document(registry: &PluginRegistry) -> Value {
    let grants = match registry.grants() {
        GrantStatus::Absent => json!({"status": "absent"}),
        GrantStatus::Read { records } => json!({"status": "read", "records": records}),
        GrantStatus::Malformed(fault) => {
            json!({"status": "malformed", "reason": fault.to_string()})
        }
    };
    let plugins: Vec<Value> = registry
        .sources()
        .iter()
        .map(|source| {
            let others: Vec<String> = match &source.state {
                SourceState::Duplicate { others } => others
                    .iter()
                    .map(|other| other.display().to_string())
                    .collect(),
                _ => Vec::new(),
            };
            json!({
                "source": source.kind.name(),
                "extension": source.owner,
                "id": source.id,
                "directory": source.declared.display().to_string(),
                "resolved": source.directory.display().to_string(),
                "label": source.state.label(),
                "reason": source.state.reason(),
                "others": others,
                "actions": source.actions.iter().map(action_json).collect::<Vec<_>>(),
                "observations": source.observations.iter().map(observation_json).collect::<Vec<_>>(),
            })
        })
        .collect();
    let legacy: Vec<Value> = registry
        .legacy()
        .iter()
        .map(|legacy| match legacy {
            PluginLegacy::File {
                path,
                beside_replacement,
            } => json!({
                "kind": "file",
                "label": legacy.label(),
                "path": path.display().to_string(),
                "beside_declaration": beside_replacement,
                "reason": legacy.reason(),
            }),
            PluginLegacy::UnresolvedBinding { id, key } => json!({
                "kind": "binding",
                "label": legacy.label(),
                "id": id,
                "key": key,
                "reason": legacy.reason(),
            }),
        })
        .collect();
    json!({"grants": grants, "plugins": plugins, "legacy": legacy})
}

fn action_json(action: &PluginAction) -> Value {
    json!({
        "id": action.id,
        "title": action.title,
        "key": action.key,
        "scopes": scopes(&action.scopes),
        "mode": mode(action.mode),
        "requires": action.requires,
    })
}

fn observation_json(observation: &PluginObservation) -> Value {
    json!({"id": observation.id, "scopes": scopes(&observation.scopes)})
}

/// The inventory as text: the grants, each declaration with its label and reason or its contributions, then the
/// legacy rows.
pub(crate) fn text(registry: &PluginRegistry) -> String {
    let mut out = format!("Grants: {}\n", registry.grants().summary());
    if registry.sources().is_empty() {
        out.push_str("\nNo plugin declarations found.\n");
    }
    for source in registry.sources() {
        out.push_str(&format!(
            "\n{} [{}] {}\n",
            one_line(id(source)),
            one_line(&kind(source)),
            source.state.label()
        ));
        out.push_str(&format!("  Path    {}\n", shown(&source.declared)));
        if source.directory != source.declared {
            out.push_str(&format!("  Links   {}\n", shown(&source.directory)));
        }
        if let Some(reason) = source.state.reason() {
            out.push_str(&format!("  Why     {}\n", one_line(&reason)));
        }
        if let SourceState::Duplicate { others } = &source.state {
            for other in others {
                out.push_str(&format!("  Also    {}\n", shown(other)));
            }
        }
        for action in &source.actions {
            out.push_str(&format!(
                "  Action  {}  key {}  scopes {}  mode {}",
                one_line(&action.id),
                one_line(&action.key.to_string()),
                scopes(&action.scopes).join(", "),
                mode(action.mode)
            ));
            if let Some(requires) = &action.requires {
                out.push_str(&format!("  requires {}", one_line(requires)));
            }
            out.push('\n');
        }
        for observation in &source.observations {
            out.push_str(&format!(
                "  Observe {}  scopes {}\n",
                one_line(&observation.id),
                scopes(&observation.scopes).join(", ")
            ));
        }
    }
    if !registry.legacy().is_empty() {
        out.push_str("\nLegacy\n");
    }
    for legacy in registry.legacy() {
        out.push_str(&format!("\n{}\n", legacy.label()));
        match legacy {
            PluginLegacy::File { path, .. } => {
                out.push_str(&format!("  Path    {}\n", shown(path)));
            }
            PluginLegacy::UnresolvedBinding { id, key } => {
                out.push_str(&format!(
                    "  Binding {} = {}\n",
                    one_line(id),
                    one_line(&key.to_string())
                ));
            }
        }
        if let Some(reason) = legacy.reason() {
            out.push_str(&format!("  {}\n", one_line(reason)));
        }
    }
    out
}

/// The doctor rows: a pass for each enabled declaration, a failure for each invalid or duplicate one, a warning
/// for each ungranted workspace or extension declaration, each older `plugin.py`, and each unresolved `plugin.`
/// binding. A declaration an extension's adoption does not take gives no row.
pub(crate) fn doctor(registry: &PluginRegistry, program: &str) -> Vec<ProbeResult> {
    let mut results = Vec::new();
    // Names, paths and reasons come from the workspace being judged, so each row is one safe line.
    let row = |status, name: String, message: String, remediation: Option<String>| ProbeResult {
        source: SOURCE.to_owned(),
        name: one_line(&name),
        status,
        message: one_line(&message),
        remediation,
    };
    let guide = format!(
        "`{program} inspect plugins` lists every declaration; `{program} context dashboard` describes them."
    );
    for source in registry.sources() {
        let name = format!("{} [{}]", id(source), kind(source));
        let reason = source.state.reason().unwrap_or_default();
        match &source.state {
            SourceState::Enabled => results.push(row(
                CheckStatus::Pass,
                name,
                source.state.label().to_owned(),
                None,
            )),
            SourceState::Invalid(_) => results.push(row(
                CheckStatus::Fail,
                name,
                format!("invalid: {reason} ({})", source.declared.display()),
                Some(format!("Fix the declaration's winter-plugin.toml. {guide}")),
            )),
            SourceState::Duplicate { others } => {
                let others: Vec<String> = others
                    .iter()
                    .map(|other| other.display().to_string())
                    .collect();
                results.push(row(
                    CheckStatus::Fail,
                    name,
                    format!(
                        "duplicate: {reason} ({}; also {})",
                        source.directory.display(),
                        others.join(", ")
                    ),
                    Some(format!("Keep one enabled declaration of this id. {guide}")),
                ));
            }
            SourceState::NotGranted => results.push(row(
                CheckStatus::Warn,
                name,
                format!("not granted: {reason} ({})", source.directory.display()),
                Some(format!(
                    "Add an [[enable]] record to ~/.config/winter/dashboard.toml to run it. {guide}"
                )),
            )),
            SourceState::Refused(_) => {}
        }
    }
    for legacy in registry.legacy() {
        let (name, message) = match legacy {
            PluginLegacy::File { path, .. } => (
                legacy.label().to_owned(),
                match legacy.reason() {
                    Some(reason) => format!("{}; {reason}", path.display()),
                    None => path.display().to_string(),
                },
            ),
            PluginLegacy::UnresolvedBinding { id, key } => (
                format!("{} {id} = {key}", legacy.label()),
                legacy.reason().unwrap_or_default().to_owned(),
            ),
        };
        results.push(row(
            CheckStatus::Warn,
            name,
            message,
            Some(format!("Replace it as {} says.", legacy.guide())),
        ));
    }
    results
}

/// A path as one safe line.
fn shown(path: &std::path::Path) -> String {
    one_line(&path.display().to_string())
}
