//! The plugin inventory: what the launch found and why each source is or is not enabled.
//!
//! Every path, id, title, and key is file text, so each passes through `wrap`, which sanitizes it. A command value is
//! never shown.

use ratatui_core::style::{Modifier, Style};
use ratatui_core::text::Line;

use super::PALETTE;
use super::detail::wrap;
use crate::dashboard::keymap::plugin_keys::{PluginBindings, keys_text};
use crate::dashboard::plugins::{
    GrantStatus, MIGRATION_GUIDE, PluginLegacy, PluginRegistry, PluginSource, SourceKind,
    SourceState,
};

/// The inventory's rows at `width` cells.
pub(super) fn lines(
    registry: &PluginRegistry,
    bindings: &PluginBindings,
    width: usize,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let dim = Style::new().add_modifier(Modifier::DIM);
    let row = |lines: &mut Vec<Line<'static>>, text: String, style: Style| {
        wrap(lines, &text, width, style);
    };

    row(&mut lines, grants(registry.grants()), Style::new());
    row(
        &mut lines,
        "Plugin changes need a dashboard restart.".to_owned(),
        dim,
    );
    row(&mut lines, format!("Read: {MIGRATION_GUIDE}"), dim);

    lines.push(Line::default());
    lines.push(Line::styled("Plugins", PALETTE.section()));
    if registry.sources().is_empty() {
        row(&mut lines, "No plugin declarations found.".to_owned(), dim);
    }
    for source in registry.sources() {
        lines.push(Line::default());
        row(&mut lines, headline(source), bold);
        row(
            &mut lines,
            format!("  Path    {}", source.declared.display()),
            Style::new(),
        );
        if source.directory != source.declared {
            row(
                &mut lines,
                format!("  Links   {}", source.directory.display()),
                Style::new(),
            );
        }
        for detail in state_lines(source) {
            row(&mut lines, format!("  {detail}"), Style::new());
        }
        for action in &source.actions {
            row(
                &mut lines,
                format!(
                    "  Action  {}.{}  key {}  {}",
                    source.id.as_deref().unwrap_or("?"),
                    action.id,
                    action.key,
                    action.title
                ),
                Style::new(),
            );
        }
        row(&mut lines, format!("  Read    {MIGRATION_GUIDE}"), dim);
    }

    lines.push(Line::default());
    lines.push(Line::styled("Plugin keys", PALETTE.section()));
    if bindings.effective.is_empty() {
        row(&mut lines, "No plugin key takes effect.".to_owned(), dim);
    }
    for effective in &bindings.effective {
        let Some(entry) = bindings.actions.get(effective.handle) else {
            continue;
        };
        row(
            &mut lines,
            format!(
                "  {}  {}  {}  {}",
                effective.area.label(),
                keys_text(&effective.keys),
                entry.binding_id(),
                entry.title
            ),
            Style::new(),
        );
    }
    if !bindings.reports.is_empty() {
        lines.push(Line::default());
        lines.push(Line::styled("Key conflicts", PALETTE.section()));
    }
    for report in &bindings.reports {
        row(&mut lines, format!("  {report}"), Style::new());
    }

    if !registry.legacy().is_empty() {
        lines.push(Line::default());
        lines.push(Line::styled("Legacy", PALETTE.section()));
    }
    for legacy in registry.legacy() {
        lines.push(Line::default());
        match legacy {
            PluginLegacy::File { path, .. } => {
                row(&mut lines, legacy.label().to_owned(), bold);
                row(
                    &mut lines,
                    format!("  Path    {}", path.display()),
                    Style::new(),
                );
            }
            PluginLegacy::UnresolvedBinding { id, key } => {
                row(&mut lines, legacy.label().to_owned(), bold);
                row(&mut lines, format!("  Binding {id} = {key}"), Style::new());
            }
        }
        if let Some(reason) = legacy.reason() {
            row(&mut lines, format!("  {reason}"), Style::new());
        }
        row(&mut lines, format!("  Read    {}", legacy.guide()), dim);
    }
    lines
}

fn grants(status: &GrantStatus) -> String {
    format!("Grants: {}", status.summary())
}

fn headline(source: &PluginSource) -> String {
    let kind = match source.kind {
        SourceKind::Extension => format!("extension {}", source.owner.as_deref().unwrap_or("?")),
        kind => kind.name().to_owned(),
    };
    format!(
        "{} [{kind}] {}",
        source.id.as_deref().unwrap_or("(unknown id)"),
        source.state.label()
    )
}

fn state_lines(source: &PluginSource) -> Vec<String> {
    let mut lines: Vec<String> = source
        .state
        .reason()
        .map(|reason| format!("Why     {reason}"))
        .into_iter()
        .collect();
    if let SourceState::Duplicate { others } = &source.state {
        lines.extend(
            others
                .iter()
                .map(|other| format!("Also    {}", other.display())),
        );
    }
    lines
}
