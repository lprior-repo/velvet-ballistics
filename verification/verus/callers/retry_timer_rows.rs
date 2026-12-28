const CALLS: [&str; 1] = ["timer_kernel::after"];

#[path = "crates/vb_runtime/src/runtime/retry_recovery/timer_rows.rs"]
mod timer_rows {
impl RetryTimerRows {
    pub(in crate::runtime) fn push(
        &mut self,
        row: &JournalEvent,
        facts: &RunFacts<'_>,
        tenant: Option<vb_core::ids::TenantId>,
    ) {
        self.tail = timer_kernel::after(self.tail, tail_row(row));
        match self.tail {
            Tail::Absent => {
                self.timer = None;
                self.rows.clear();
            }
            Tail::Rows(0) => self.open(row, &CheckpointFacts { run: facts, tenant }),
            Tail::Rows(_) => self.rows.push(row.clone()),
            Tail::Over => self.resolve(),
        }
        self.last_failure = failure_row(row);
        self.last_schedule = scheduled_action(row);
        if let Some(schedule) = self.last_schedule {
            replace_schedule(&mut self.schedules, schedule);
        }
    }

    fn open(&mut self, row: &JournalEvent, facts: &CheckpointFacts<'_>) {
        self.rows.clear();
        let JournalEvent::RetryTimerScheduled { step, timer, .. } = row else {
            return;
        };
        let proven = prove_timer(row, timer, self.last_failure, &self.schedules, facts);
        self.timer = Some(TimerRow {
            failed: timer.failed_ticket,
            proof: match proven {
                Ok(checkpoint) => TimerProof::Open(Box::new(OpenTimer {
                    step: *step,
                    timer: timer.clone(),
                    checkpoint,
                })),
                Err(refusal) => TimerProof::Refused(refusal),
            },
        });
    }

    fn resolve(&mut self) {
        self.rows.clear();
        if let Some(timer) = &mut self.timer
            && matches!(timer.proof, TimerProof::Open(_))
        {
            timer.proof = TimerProof::Resolved;
        }
    }

    pub(super) fn behind_resolved(
        &self,
        failed: vb_core::ActionTicket,
    ) -> RuntimeResult<TimerRecovery> {
        match self.last_schedule {
            Some(newest) if newest.ticket.step != failed.step => Ok(TimerRecovery::NoBoundary),
            Some(newest) if newest.ticket.seq > failed.seq => {
                Ok(TimerRecovery::LaterInvocation(newest.ticket))
            }
            Some(_) => Err(invalid("rescheduled action tail length")),
            None => Ok(TimerRecovery::NoBoundary),
        }
    }

}

const fn tail_row(row: &JournalEvent) -> Row {
    match row {
        JournalEvent::RetryTimerScheduled { .. } => Row::Timer,
        JournalEvent::RetryCheckpoint { .. } => Row::Checkpoint,
        _ => Row::Other,
    }
}

}

