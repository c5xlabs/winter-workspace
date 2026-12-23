//! What `plugin observe` and `plugin act` print, and whether a run they print counts as a success.

use serde_json::{Value, json};

use super::{
    Act, ActRun, BatchRun, Ended, Observe, item_failed, item_json, item_text, needs_target,
    reply_json, request_value, subject_name,
};
use crate::dashboard::plugins::report::mode;

const OVERSIZED: &str = "the subject is too large to send even alone";

fn oversized(observe: &Observe<'_>) -> Vec<String> {
    observe.plan.oversized.iter().map(subject_name).collect()
}

/// The requests an observation would send, as one JSON document.
pub(crate) fn observe_request_document(name: &str, observe: &Observe<'_>) -> Value {
    let requests: Vec<Value> = observe
        .plan
        .batches
        .iter()
        .map(|batch| request_value(&batch.request))
        .collect();
    json!({"observation": name, "requests": requests, "oversized": oversized(observe)})
}

/// The requests an observation would send, one per line.
pub(crate) fn observe_request_bytes(observe: &Observe<'_>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for batch in &observe.plan.batches {
        bytes.extend_from_slice(&batch.request);
        bytes.push(b'\n');
    }
    bytes
}

/// One notice for each subject too large to send.
pub(crate) fn observe_oversized_notices(observe: &Observe<'_>) -> Vec<String> {
    oversized(observe)
        .iter()
        .map(|subject| format!("{subject}: {OVERSIZED}"))
        .collect()
}

/// How an observation run went, rendered both ways.
pub(crate) struct ObserveReport {
    pub document: Value,
    pub text: String,
    pub failed: bool,
}

/// Renders an observation run; it failed when a subject was oversized, a batch failed, or an item failed.
pub(crate) fn observe_report(
    name: &str,
    observe: &Observe<'_>,
    batches: &[BatchRun],
    show: bool,
) -> ObserveReport {
    let oversized = oversized(observe);
    let mut failed = !oversized.is_empty();
    let mut text = String::new();
    let mut documents = Vec::new();
    for batch in batches {
        let (items, error) = match &batch.result {
            Ok(items) => {
                failed |= items.iter().any(|(_, outcome)| item_failed(outcome));
                for (subject, outcome) in items {
                    text.push_str(&item_text(subject, outcome, show));
                    text.push('\n');
                }
                (
                    items
                        .iter()
                        .map(|(subject, outcome)| item_json(subject, outcome, show))
                        .collect::<Vec<_>>(),
                    None,
                )
            }
            Err(error) => {
                failed = true;
                for subject in &batch.subjects {
                    text.push_str(&format!(
                        "{}: batch failed: {error}\n",
                        subject_name(subject)
                    ));
                }
                (Vec::new(), Some(error.to_string()))
            }
        };
        documents.push(json!({
            "request": request_value(&batch.request),
            "reply": reply_json(batch.exchanged.as_ref(), show),
            "subjects": batch.subjects.iter().map(subject_name).collect::<Vec<_>>(),
            "error": error,
            "items": items,
        }));
    }
    for subject in &oversized {
        text.push_str(&format!("{subject}: {OVERSIZED}\n"));
    }
    ObserveReport {
        document: json!({"observation": name, "batches": documents, "oversized": oversized}),
        text,
        failed,
    }
}

/// The notice that a run adds the target its observer returns, for an action with `requires`.
pub(crate) fn act_request_notice(act: &Act<'_>) -> Option<String> {
    act.action.requires.as_ref().map(|observer| {
        format!(
            "a run adds the `target` that observation {observer} returns for {}",
            act.subject
        )
    })
}

/// The request an action would send, as one JSON document.
pub(crate) fn act_request_document(name: &str, act: &Act<'_>) -> Value {
    json!({"action": name, "subject": act.subject.to_string(), "request": act.request, "requires": act.action.requires})
}

/// The request an action would send, as one line.
pub(crate) fn act_request_bytes(act: &Act<'_>) -> Vec<u8> {
    let mut bytes = act.request.to_string().into_bytes();
    bytes.push(b'\n');
    bytes
}

/// Whether an action run succeeded.
pub(crate) fn act_succeeded(ran: &ActRun) -> bool {
    matches!(ran.ended, Some(Ended::Succeeded))
}

fn summary(act: &Act<'_>, ran: &ActRun) -> String {
    let title = &act.action.title;
    match &ran.ended {
        None => format!("{title} did not run: {}", needs_target()),
        Some(ended) => ended.summary(title),
    }
}

/// An action run as one JSON document: the observation, target, request, reply, and outcome.
pub(crate) fn act_document(name: &str, act: &Act<'_>, ran: &ActRun, show: bool) -> Value {
    let observation = ran.observed.as_ref().map(|observed| {
        let (items, error) = match &observed.result {
            Ok(items) => (
                items
                    .iter()
                    .map(|(subject, outcome)| item_json(subject, outcome, show))
                    .collect::<Vec<_>>(),
                None,
            ),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        json!({
            "request": request_value(&observed.request),
            "reply": reply_json(observed.exchanged.as_ref(), show),
            "error": error,
            "items": items,
        })
    });
    let target = match (&ran.target, show) {
        (None, _) => Value::Bool(false),
        (Some(target), true) => Value::Object(target.clone()),
        (Some(_), false) => Value::Bool(true),
    };
    let (kind, reason) = match &ran.ended {
        None => ("no_target", Some(needs_target().to_owned())),
        Some(ended) => (
            ended.kind(),
            (!matches!(ended, Ended::Succeeded)).then(|| ended.reason()),
        ),
    };
    let mut request = ran
        .prepared
        .as_deref()
        .map_or(act.request.clone(), request_value);
    if let Value::Object(object) = &mut request {
        object.remove("target");
    }
    json!({
        "action": name,
        "subject": act.subject.to_string(),
        "mode": mode(act.action.mode),
        "observation": observation,
        "target": target,
        "request": request,
        "sent": ran.sent.is_some(),
        "reply": reply_json(ran.exchanged.as_ref(), true),
        "outcome": kind,
        "reason": reason,
        "summary": summary(act, ran),
    })
}

/// An action run as text: one line per observed item, then the summary.
pub(crate) fn act_text(act: &Act<'_>, ran: &ActRun, show: bool) -> String {
    let mut text = String::new();
    if let Some(observed) = &ran.observed {
        match &observed.result {
            Ok(items) => {
                for (subject, outcome) in items {
                    text.push_str(&format!(
                        "observation: {}\n",
                        item_text(subject, outcome, show)
                    ));
                }
            }
            Err(error) => text.push_str(&format!("observation failed: {error}\n")),
        }
    }
    text.push_str(&summary(act, ran));
    text.push('\n');
    text
}
