use super::timer_kernel::{self, Row, Tail};
use super::validation::{ScheduledRetryAction, prove_timer, replace_schedule, scheduled_action};
use super::*;
use crate::recovery::image::ImageRefusal;

/// The latest retry timer of the run attempt that is under way, and the rows behind it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in crate::runtime) struct RetryTimerRows {
    tail: Tail,
    pub(super) timer: Option<TimerRow>,
    /// The rows behind the timer while they can still be the end of its wait.
    pub(super) rows: Vec<JournalEvent>,
    /// The last schedule of each action step, the newest one last.
    schedules: Vec<ScheduledRetryAction>,
    last_failure: Option<FailureRow>,
    last_schedule: Option<ScheduledRetryAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct TimerRow {
    pub(super) failed: vb_core::ActionTicket,
    pub(super) proof: TimerProof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TimerProof {
    /// Its rows and its checkpoint agree, and its wait may still be open.
    Open(Box<OpenTimer>),
    Refused(RuntimeError),
    /// It was proven, and its wait is long over.
    Resolved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OpenTimer {
    pub(super) step: vb_core::StepIdx,
    pub(super) timer: RetryTimerV1,
    pub(super) checkpoint: RunCheckpointV1,
}

impl OpenTimer {
    pub(super) const fn schedule(&self) -> super::RetryTimerSchedule<'_> {
        super::RetryTimerSchedule {
            step: self.step,
            timer: &self.timer,
        }
    }
}

/// The action failure in the last row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct FailureRow {
    pub(super) run: RunId,
    pub(super) step: vb_core::StepIdx,
    pub(super) action: vb_core::ActionId,
    pub(super) attempt: u16,
}

/// The timer as an image holds it. The checkpoint lies in the timer itself.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(in crate::runtime) struct StoredRetryTimer {
    tail: Tail,
    failed: Option<vb_core::ActionTicket>,
    open: Option<(vb_core::StepIdx, RetryTimerV1)>,
    rows: Vec<JournalEvent>,
    schedules: Vec<ScheduledRetryAction>,
    last_failure: Option<FailureRow>,
    last_schedule: Option<ScheduledRetryAction>,
}

impl RetryTimerRows {
    /// Nothing when the timer was refused.
    pub(in crate::runtime) fn stored(&self) -> Option<StoredRetryTimer> {
        let open = match self.timer.as_ref().map(|timer| &timer.proof) {
            Some(TimerProof::Refused(_)) => return None,
            Some(TimerProof::Open(open)) => Some((open.step, open.timer.clone())),
            Some(TimerProof::Resolved) | None => None,
        };
        Some(StoredRetryTimer {
            tail: self.tail,
            failed: self.timer.as_ref().map(|timer| timer.failed),
            open,
            rows: self.rows.clone(),
            schedules: self.schedules.clone(),
            last_failure: self.last_failure,
            last_schedule: self.last_schedule,
        })
    }

    pub(in crate::runtime) fn from_stored(stored: StoredRetryTimer) -> Result<Self, ImageRefusal> {
        let proof = match stored.open {
            Some((step, timer)) => TimerProof::Open(Box::new(OpenTimer {
                step,
                checkpoint: postcard::from_bytes(&timer.checkpoint).map_err(|_| {
                    ImageRefusal::Body {
                        part: "retry timer checkpoint",
                    }
                })?,
                timer,
            })),
            None => TimerProof::Resolved,
        };
        Ok(Self {
            tail: stored.tail,
            timer: stored.failed.map(|failed| TimerRow { failed, proof }),
            rows: stored.rows,
            schedules: stored.schedules,
            last_failure: stored.last_failure,
            last_schedule: stored.last_schedule,
        })
    }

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

    /// How many rows stand behind the timer. Four stand for more.
    #[cfg(test)]
    pub(in crate::runtime) fn rows_behind(&self) -> Option<usize> {
        match self.tail {
            Tail::Absent => None,
            Tail::Rows(rows) => Some(usize::from(rows)),
            Tail::Over => Some(4),
        }
    }

    /// Neither the rows nor the checkpoint are asked for again.
    fn resolve(&mut self) {
        self.rows.clear();
        if let Some(timer) = &mut self.timer
            && matches!(timer.proof, TimerProof::Open(_))
        {
            timer.proof = TimerProof::Resolved;
        }
    }

    /// What a timer says whose wait is long over: a ticket of its step in the last row is
    /// a later invocation, and an older one has no place there.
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

const fn failure_row(row: &JournalEvent) -> Option<FailureRow> {
    match row {
        JournalEvent::ActionFailedEvent {
            run,
            step,
            action,
            attempt,
            ..
        } => Some(FailureRow {
            run: *run,
            step: *step,
            action: *action,
            attempt: *attempt,
        }),
        _ => None,
    }
}
