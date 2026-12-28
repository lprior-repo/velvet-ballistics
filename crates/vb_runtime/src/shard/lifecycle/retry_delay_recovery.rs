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
        self.fencing_tokens.reserve_failed(checkpoint.run_id)?;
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

    /// The admission may still refuse the run, so this comes after it.
    fn publish_failed_ticket(
        &mut self,
        boundary: crate::recovery::RecoveredRunBoundary,
    ) -> RuntimeResult<()> {
        let Some(ticket) = boundary.retry_timer().map(|timer| timer.failed_ticket) else {
            return Ok(());
        };
        self.fencing_tokens
            .restore(ticket.run, ticket.fencing_token);
        self.fencing_tokens.remember_failed(ticket)
    }

    fn restore_retry_boundary_frame(
        &self,
        state: &mut RunState,
        boundary: crate::recovery::RecoveredRunBoundary,
    ) -> RuntimeResult<()> {
        if let Some(timer) = boundary.retry_timer() {
            state
                .frame
                .mark_running(timer.step)
                .and_then(|_| state.frame.mark_waiting(timer.step))
                .map_err(|_| RuntimeError::InvalidTimerFire)?;
        } else if let Some(ticket) = boundary.pending_action_ticket() {
            state
                .frame
                .mark_running(ticket.ticket().step)
                .map_err(|_| RuntimeError::InvalidActionCompletion)?;
        }
        Ok(())
    }
}

fn retry_deadline(deadline_unix_ms: u64) -> RuntimeResult<std::time::Instant> {
    let remaining = deadline_unix_ms
        .saturating_sub(retry_wall_clock()?)
        .checked_add(1)
        .ok_or(RuntimeError::InvalidTimerFire)?;
    retry_instant(remaining)
}

fn retry_wall_clock() -> RuntimeResult<u64> {
    crate::shard::helpers::wall_clock_millis_since_epoch().ok_or(RuntimeError::InvalidTimerFire)
}

fn retry_instant(remaining_ms: u64) -> RuntimeResult<std::time::Instant> {
    crate::shard::helpers::timer::monotonic_now()
        .checked_add(std::time::Duration::from_millis(remaining_ms))
        .ok_or(RuntimeError::InvalidTimerFire)
}
