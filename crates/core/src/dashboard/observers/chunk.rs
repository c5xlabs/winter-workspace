//! The read worker of one observation batch: check the plugin directory, hand the batch to the observer program
//! once under its own trace root, and decode what it replies.
//!
//! The request, the reply, the argument vector and the program's output are data: none of them reaches a span or a
//! diagnostic.

use super::{Chunk, ChunkError, Observed};
use crate::dashboard::observation::{Batch, BatchError, ItemOutcome, Subject};
use crate::dashboard::plugins::{PluginObservation, PluginRegistry, PluginSource, Recheck};
use crate::dashboard::programs::{self, NonInteractive};
use crate::dashboard::work::{Outcome, WorkerPorts};
use crate::diagnostics::Diagnostics;
use crate::files::ReadFiles;
use crate::programs::{Exchanged, Outcome as Exchange, RunPrograms};
use crate::trace::{
    CommandTracer, PLUGIN_ATTRIBUTE, PLUGIN_OBSERVER_ATTRIBUTE, PLUGIN_OUTCOME_ATTRIBUTE,
};

/// The operation under the chunk's root.
const OPERATION: &str = "plugin observation";

/// The work that observes `chunk`.
pub(crate) fn task(
    chunk: Chunk,
) -> impl FnOnce(&WorkerPorts<'_>, &mut Diagnostics<'_>) -> Outcome + Send {
    move |ports, _| Outcome::Observed(Box::new(run(ports, chunk)))
}

fn run(ports: &WorkerPorts<'_>, chunk: Chunk) -> Observed {
    // A key is built from these indexes of this registry.
    let source = &chunk.registry.sources()[chunk.key.owner as usize];
    let observation = &source.observations[chunk.key.observer as usize];
    let (result, _) = exchange(
        &Ports {
            files: ports.files,
            programs: ports.programs,
            tracer: ports.tracer,
            cancelled: ports.cancelled,
        },
        &chunk.registry,
        source,
        observation,
        &chunk.batch,
    );
    Observed {
        key: chunk.key,
        generation: chunk.generation,
        subjects: chunk.batch.subjects(),
        result,
    }
}

/// The outcome of each subject of a batch, or why the batch as a whole yielded nothing.
pub(crate) type Decoded = Result<Vec<(Subject, ItemOutcome)>, ChunkError>;

/// What one batch's exchange reaches.
pub(crate) struct Ports<'p> {
    pub files: &'p dyn ReadFiles,
    pub programs: &'p dyn RunPrograms,
    pub tracer: &'p dyn CommandTracer,
    pub cancelled: &'p (dyn Fn() -> bool + Sync),
}

/// Checks `source` against disk, hands `batch` to the program of `observation` once under an operation span, and
/// decodes the reply. Answers the decoded outcomes and the exchange, when the program was started.
pub(crate) fn exchange(
    ports: &Ports<'_>,
    registry: &PluginRegistry,
    source: &PluginSource,
    observation: &PluginObservation,
    batch: &Batch,
) -> (Decoded, Option<Exchanged>) {
    let mut span = ports.tracer.operation(
        OPERATION,
        &[
            (PLUGIN_ATTRIBUTE, &batch.owner),
            (PLUGIN_OBSERVER_ATTRIBUTE, &batch.observer),
        ],
    );
    let (result, exchanged) = observe(
        ports,
        registry,
        source,
        observation,
        batch,
        span.child_context(),
    );
    let kind = kind(&result);
    span.set_attribute(PLUGIN_OUTCOME_ATTRIBUTE, kind);
    if result.is_err() {
        span.failed(kind);
    }
    (result, exchanged)
}

/// The kind of ending, as a span records it: a name, never a value.
fn kind(result: &Result<Vec<(Subject, ItemOutcome)>, ChunkError>) -> &'static str {
    match result {
        Ok(_) => "succeeded",
        Err(ChunkError::Restart(_)) => "restart",
        Err(ChunkError::Batch(BatchError::Failed(Exchange::Cancelled))) => "cancelled",
        Err(ChunkError::Batch(BatchError::Failed(_))) => "failed",
        Err(ChunkError::Batch(BatchError::InvalidReply)) => "invalid_reply",
    }
}

fn observe(
    ports: &Ports<'_>,
    registry: &PluginRegistry,
    source: &PluginSource,
    observation: &PluginObservation,
    batch: &Batch,
    context: Option<(String, Option<String>)>,
) -> (Decoded, Option<Exchanged>) {
    if let Recheck::Restart(reason) = registry.recheck(ports.files, source) {
        return (Err(ChunkError::Restart(reason)), None);
    }
    let exchanged = programs::background(
        &NonInteractive(ports.programs),
        observation.command.argv(),
        &source.directory,
        &batch.request,
        context,
        ports.cancelled,
    );
    let result = batch.decode(&exchanged).map_err(ChunkError::Batch);
    (result, Some(exchanged))
}
