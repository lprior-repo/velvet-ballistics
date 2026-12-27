use super::{Runtime, RuntimePendingBoundarySnapshot};
use crate::RuntimeError;
use crate::shard::impl_::ShutdownDrain;
use vb_storage::JournalWriterFlushReport;

const DETAIL_LIMIT_PER_SHARD: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownPhase {
    ShardDrain { shard: usize },
    JournalDrain,
    QuotaRelease,
}

#[must_use]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShutdownReport {
    commands_drained: usize,
    remaining: RuntimePendingBoundarySnapshot,
    timers_released: usize,
    journal: JournalWriterFlushReport,
}

impl ShutdownReport {
    #[must_use]
    pub const fn commands_drained(&self) -> usize {
        self.commands_drained
    }

    #[must_use]
    pub const fn remaining(&self) -> &RuntimePendingBoundarySnapshot {
        &self.remaining
    }

    #[must_use]
    pub const fn timers_released(&self) -> usize {
        self.timers_released
    }

    #[must_use]
    pub const fn journal(&self) -> JournalWriterFlushReport {
        self.journal
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("shutdown failed during {phase:?}: {cause}")]
pub struct ShutdownFailure {
    phase: ShutdownPhase,
    #[source]
    cause: Box<RuntimeError>,
    remaining: RuntimePendingBoundarySnapshot,
    completed_shards: usize,
}

impl ShutdownFailure {
    #[must_use]
    pub const fn phase(&self) -> ShutdownPhase {
        self.phase
    }

    #[must_use]
    pub fn cause(&self) -> &RuntimeError {
        &self.cause
    }

    #[must_use]
    pub const fn remaining(&self) -> &RuntimePendingBoundarySnapshot {
        &self.remaining
    }

    #[must_use]
    pub const fn completed_shards(&self) -> usize {
        self.completed_shards
    }

    fn capture(
        runtime: &Runtime,
        phase: ShutdownPhase,
        cause: RuntimeError,
        completed_shards: usize,
    ) -> Self {
        Self {
            phase,
            cause: Box::new(cause),
            remaining: runtime.pending_boundary_snapshot(DETAIL_LIMIT_PER_SHARD),
            completed_shards,
        }
    }
}

pub(super) fn shutdown(runtime: &mut Runtime) -> Result<ShutdownReport, ShutdownFailure> {
    let drain = quiesce(runtime)?;
    let mut journal = drain_journal(runtime)?;
    journal.drained = journal.drained.saturating_add(drain.rows);
    journal.written = journal.written.saturating_add(drain.rows);
    release_timers(runtime, drain.commands, journal)
}

fn quiesce(runtime: &mut Runtime) -> Result<ShutdownDrain, ShutdownFailure> {
    let mut total = ShutdownDrain::default();
    for index in 0..runtime.shards.len() {
        let drain = quiesce_shard(runtime, index)?;
        total.commands = total.commands.saturating_add(drain.commands);
        total.rows = total.rows.saturating_add(drain.rows);
    }
    Ok(total)
}

fn quiesce_shard(runtime: &mut Runtime, index: usize) -> Result<ShutdownDrain, ShutdownFailure> {
    runtime
        .shards
        .get_mut(index)
        .ok_or(RuntimeError::RunNotFound)
        .and_then(crate::shard::Shard::quiesce_for_shutdown)
        .map_err(|error| {
            ShutdownFailure::capture(
                runtime,
                ShutdownPhase::ShardDrain { shard: index },
                error,
                index,
            )
        })
}

fn drain_journal(runtime: &Runtime) -> Result<JournalWriterFlushReport, ShutdownFailure> {
    runtime.journal.drain_for_shutdown().map_err(|error| {
        ShutdownFailure::capture(
            runtime,
            ShutdownPhase::JournalDrain,
            error,
            runtime.shards.len(),
        )
    })
}

fn release_timers(
    runtime: &mut Runtime,
    commands_drained: usize,
    journal: JournalWriterFlushReport,
) -> Result<ShutdownReport, ShutdownFailure> {
    for shard in &mut runtime.shards {
        if let Err(error) = shard.release_all_admission_quotas() {
            return Err(ShutdownFailure::capture(
                runtime,
                ShutdownPhase::QuotaRelease,
                error,
                runtime.shards.len(),
            ));
        }
    }
    let remaining = runtime.pending_boundary_snapshot(DETAIL_LIMIT_PER_SHARD);
    let timers_released = remaining.pending_timer_count();
    for shard in &mut runtime.shards {
        shard.clear_pending_timers();
    }
    Ok(ShutdownReport {
        commands_drained,
        remaining,
        timers_released,
        journal,
    })
}
