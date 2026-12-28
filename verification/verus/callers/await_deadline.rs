const CALLS: [&str; 2] = ["await_deadline::remaining_ms", "await_deadline::due_at"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_prepare.rs"]
mod chunk_005_prepare {
fn recovered_awaiting_deadline(
    state: &RunState,
    step: StepIdx,
    deadline_unix_ms: Option<u64>,
) -> std::time::Instant {
    let (Some(deadline), Some(wall)) = (
        deadline_unix_ms,
        crate::shard::helpers::wall_clock_millis_since_epoch(),
    ) else {
        return awaiting_deadline(state, step);
    };
    let full = awaiting_full_millis(state, step);
    let left = crate::shard::await_deadline::remaining_ms(wall, deadline, full);
    saturating_await_deadline(
        crate::shard::helpers::timer::monotonic_now(),
        std::time::Duration::from_millis(left),
    )
}

impl Shard {
    pub(crate) fn awaiting_deadline_event(
        &self,
        run: RunId,
        state: &RunState,
        step: StepIdx,
    ) -> Option<RuntimeJournalEvent> {
        self.journal.storage_journal()?;
        let now = crate::shard::helpers::wall_clock_millis_since_epoch()?;
        let full = awaiting_full_millis(state, step);
        Some(RuntimeJournalEvent::SuspensionDeadline {
            run,
            step,
            deadline_unix_ms: crate::shard::await_deadline::due_at(now, full),
        })
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/retry_delay_recovery.rs"]
mod retry_delay_recovery {
impl Shard {
    fn recovered_retry_timer(
        &mut self,
        boundary: crate::recovery::RecoveredRunBoundary,
        checkpoint: Option<&crate::run_checkpoint::RunCheckpointV1>,
    ) -> RuntimeResult<Option<PendingTimer>> {
        let Some(timer) = boundary.retry_timer() else {
            return Ok(None);
        };
        let checkpoint = checkpoint.ok_or(RuntimeError::InvalidTimerFire)?;
        if checkpoint.retry_step != timer.step || timer.generation == 0 {
            return Err(RuntimeError::InvalidTimerFire);
        }
        self.reserve_pending_timer_slot(checkpoint.run_id)?;
        self.fencing_tokens
            .restore(checkpoint.run_id, timer.failed_ticket.fencing_token);
        self.fencing_tokens.remember_failed(timer.failed_ticket)?;
        let left = crate::shard::await_deadline::remaining_ms(
            retry_wall_clock()?,
            timer.deadline_unix_ms,
            timer.delay_ms,
        );
        let deadline = retry_instant(left)?;
        Ok(Some(PendingTimer {
            step: timer.step,
            generation: timer.generation,
            deadline,
            kind: PendingTimerKind::Wait,
        }))
    }
}
}
