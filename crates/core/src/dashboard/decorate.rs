//! How observation marks read on every screen: each observer's segment is what it said. A failed or unavailable mark,
//! and every segment where detail names its plugin, opens with the plugin's id.

use ratatui_core::style::{Color, Modifier, Style};
use ratatui_core::text::{Line, Span};

use super::PALETTE;
use super::observation::Tone;
use super::observers::State;
use super::text::one_line;

const FAILED: &str = "!";
const UNAVAILABLE: &str = "?";

/// Dim alone, also on a bold header row, where bold would hide it.
pub(super) fn muted() -> Style {
    Style::new()
        .add_modifier(Modifier::DIM)
        .remove_modifier(Modifier::BOLD)
}

fn tone(tone: Tone) -> Style {
    match tone {
        Tone::Normal => Style::new(),
        Tone::Muted => muted(),
        Tone::Accent => PALETTE.accent(),
        Tone::Success => Style::new().fg(Color::Green),
        Tone::Warning => Style::new().fg(Color::Yellow),
        Tone::Error => Style::new().fg(Color::Red),
    }
}

/// The segment of one observer, or `None` when it shows nothing. `named` opens an answer with `owner` too.
pub(super) fn segment(owner: &str, state: &State, named: bool) -> Option<Vec<Span<'static>>> {
    let content = match state {
        State::Spans { spans, .. } => spans
            .iter()
            .map(|span| Span::styled(span.text.clone(), tone(span.tone)))
            .collect(),
        State::Waiting { prior: Some(prior) } => prior
            .iter()
            .map(|span| {
                let style = tone(span.tone).patch(muted());
                Span::styled(span.text.clone(), style)
            })
            .collect(),
        State::Failed(_) => vec![Span::styled(FAILED, tone(Tone::Error))],
        State::Unavailable => vec![Span::styled(UNAVAILABLE, muted())],
        State::Empty | State::Waiting { prior: None } => return None,
    };
    let mark = matches!(state, State::Failed(_) | State::Unavailable);
    let mut segment = if named || mark {
        vec![Span::styled(format!("{}:", one_line(owner)), muted())]
    } else {
        Vec::new()
    };
    // Form style runs before measuring or wrapping. A plugin may split a
    // single grapheme (for example a joined emoji) across adjacent spans.
    for span in content {
        if let Some(previous) = segment.last_mut()
            && previous.style == span.style
        {
            previous.content.to_mut().push_str(&span.content);
        } else {
            segment.push(span);
        }
    }
    Some(segment)
}

/// Appends each mark that shows something to `line`, in the order given. Answers whether any did.
pub(super) fn append<'a>(
    line: &mut Line<'static>,
    marks: impl Iterator<Item = (Vec<Span<'static>>, Option<&'a str>)>,
) -> bool {
    let mut appended = false;
    for (segment, _) in marks {
        line.spans.push(Span::raw(" "));
        line.spans.extend(segment);
        appended = true;
    }
    appended
}

/// The spinner and count shown while `plugins` plugins have a batch in flight, or nothing when none has.
pub(super) fn observing(plugins: usize, now: std::time::Duration) -> Vec<Span<'static>> {
    if plugins == 0 {
        return Vec::new();
    }
    let noun = if plugins == 1 { "plugin" } else { "plugins" };
    vec![
        Span::styled(
            super::workspace::spinner_frame(std::time::Duration::ZERO, now).to_string(),
            PALETTE.accent(),
        ),
        Span::styled(format!(" {plugins} {noun}"), muted()),
    ]
}

/// The legend's entries for the marks that are not a plugin's own text.
pub(super) fn legend() -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for (mark, explanation, style) in [
        (FAILED, " observer failed  ", tone(Tone::Error)),
        (UNAVAILABLE, " not observed  ", muted()),
        ("…", " clipped", muted()),
    ] {
        spans.push(Span::styled(mark, style));
        spans.push(Span::styled(explanation, muted()));
    }
    spans
}
