#![forbid(unsafe_code)]

use super::schedule_kernel::{self, Row};
use crate::recovery::readers::RowReader;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use vb_core::ids::{RunId, StepIdx};
use vb_storage::{EventSeq, JournalEvent as E};

type Schedules = BTreeMap<StepIdx, (u64, u16)>;

/// What the rows of a run say about its waits and questions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SuspensionRows {
    run: Option<RunId>,
    waits: Schedules,
    asks: Schedules,
    /// Deadlines by the step and the place of the schedule that they name.
    deadlines: BTreeMap<StepIdx, BTreeMap<u64, u64>>,
    started: BTreeSet<StepIdx>,
}

impl SuspensionRows {
    /// The place and the attempt of the open schedule of a wait.
    pub(crate) fn wait(&self, step: StepIdx) -> Option<(EventSeq, u16)> {
        open(&self.waits, step)
    }

    pub(crate) fn ask(&self, step: StepIdx) -> Option<(EventSeq, u16)> {
        open(&self.asks, step)
    }

    pub(super) fn has_started(&self, step: StepIdx) -> bool {
        self.started.contains(&step)
    }

    /// The journaled deadline of the schedule at `seq`. A deadline whose schedule never
    /// became durable names another row and is not used.
    pub(crate) fn deadline(&self, step: StepIdx, seq: EventSeq) -> Option<u64> {
        self.deadlines.get(&step)?.get(&seq.get()).copied()
    }

    /// Deadlines of older schedules of this step are never asked for again.
    fn drop_deadlines(&mut self, step: StepIdx, seq: u64) {
        if let Some(deadlines) = self.deadlines.get_mut(&step) {
            deadlines.retain(|names, _| schedule_kernel::still_counts(*names, seq));
        }
    }

    fn push_turn(&mut self, row: &E) {
        let Some((pause, step, row)) = turn_of(row) else {
            return;
        };
        match pause {
            Pause::Wait => turn(&mut self.waits, step, row),
            Pause::Question => turn(&mut self.asks, step, row),
        }
        if let Row::Scheduled { seq, .. } = row {
            self.drop_deadlines(step, seq);
        }
    }
}

impl RowReader for SuspensionRows {
    fn push(&mut self, row: &E) {
        if *self.run.get_or_insert_with(|| row.run_id()) != row.run_id() {
            return;
        }
        match row {
            E::StepStarted { step, .. } => {
                self.started.insert(*step);
            }
            E::SuspensionDeadlineEvent {
                step,
                schedule_seq,
                deadline_unix_ms,
                ..
            } => {
                let deadlines = self.deadlines.entry(*step).or_default();
                deadlines.insert(schedule_seq.get(), *deadline_unix_ms);
            }
            _ => self.push_turn(row),
        }
    }
}

enum Pause {
    Wait,
    Question,
}

/// The pause that a row opens or closes.
fn turn_of(row: &E) -> Option<(Pause, StepIdx, Row)> {
    match row {
        E::WaitScheduledEvent {
            seq, step, attempt, ..
        } => Some((Pause::Wait, *step, scheduled(*seq, *attempt))),
        E::AskScheduledEvent {
            seq, step, attempt, ..
        } => Some((Pause::Question, *step, scheduled(*seq, *attempt))),
        E::WaitResolvedEvent { step, attempt, .. } => {
            Some((Pause::Wait, *step, Row::Resolved { attempt: *attempt }))
        }
        E::AskAnsweredEvent { step, attempt, .. } | E::AskTimedOutEvent { step, attempt, .. } => {
            Some((Pause::Question, *step, Row::Resolved { attempt: *attempt }))
        }
        _ => None,
    }
}

const fn scheduled(seq: EventSeq, attempt: u16) -> Row {
    Row::Scheduled {
        seq: seq.get(),
        attempt,
    }
}

fn turn(schedules: &mut Schedules, step: StepIdx, row: Row) {
    match schedule_kernel::after(schedules.get(&step).copied(), row) {
        Some(open) => {
            schedules.insert(step, open);
        }
        None => {
            schedules.remove(&step);
        }
    }
}

fn open(schedules: &Schedules, step: StepIdx) -> Option<(EventSeq, u16)> {
    schedules
        .get(&step)
        .map(|(seq, attempt)| (EventSeq::new(*seq), *attempt))
}

#[cfg(test)]
mod tests {
    use super::SuspensionRows;
    use crate::recovery::readers::read;
    use vb_core::ids::{RunId, StepIdx};

    fn pending_wait_schedule_for_step(
        events: &[vb_storage::JournalEvent],
        run: RunId,
        step: StepIdx,
    ) -> Option<(vb_storage::EventSeq, u16)> {
        let mut events = events.to_vec();
        events.retain(|event| event.run_id() == run);
        read(SuspensionRows::default(), &events).wait(step)
    }

    fn scheduled(seq: u64, step: u16, attempt: u16) -> vb_storage::JournalEvent {
        vb_storage::JournalEvent::WaitScheduledEvent {
            run: vb_core::ids::RunId::new(1),
            seq: vb_storage::EventSeq::new(seq),
            step: StepIdx::new(step),
            attempt,
        }
    }

    fn resolved(seq: u64, step: u16, attempt: u16) -> vb_storage::JournalEvent {
        vb_storage::JournalEvent::WaitResolvedEvent {
            run: vb_core::ids::RunId::new(1),
            seq: vb_storage::EventSeq::new(seq),
            step: StepIdx::new(step),
            attempt,
        }
    }

    #[test]
    fn unresolved_wait_schedule_reports_boundary() {
        let events = [scheduled(3, 0, 1)];
        assert_eq!(
            pending_wait_schedule_for_step(&events, vb_core::ids::RunId::new(1), StepIdx::ZERO),
            Some((vb_storage::EventSeq::new(3), 1))
        );
    }

    #[test]
    fn resolved_wait_schedule_clears_boundary() {
        let events = [scheduled(3, 0, 1), resolved(4, 0, 1)];
        assert_eq!(
            pending_wait_schedule_for_step(&events, vb_core::ids::RunId::new(1), StepIdx::ZERO),
            None
        );
    }

    #[test]
    fn mismatched_resolution_keeps_pending_schedule() {
        let events = [scheduled(3, 0, 1), resolved(4, 0, 2)];
        assert_eq!(
            pending_wait_schedule_for_step(&events, vb_core::ids::RunId::new(1), StepIdx::ZERO),
            Some((vb_storage::EventSeq::new(3), 1))
        );
    }

    #[test]
    fn other_step_schedule_is_ignored() {
        let events = [scheduled(3, 1, 1)];
        assert_eq!(
            pending_wait_schedule_for_step(&events, vb_core::ids::RunId::new(1), StepIdx::ZERO),
            None
        );
    }

    #[test]
    fn other_run_schedule_and_resolution_are_ignored() {
        let foreign_resolved = vb_storage::JournalEvent::WaitResolvedEvent {
            run: vb_core::ids::RunId::new(2),
            seq: vb_storage::EventSeq::new(4),
            step: StepIdx::ZERO,
            attempt: 1,
        };
        let events = [scheduled(3, 0, 1), foreign_resolved];
        assert_eq!(
            pending_wait_schedule_for_step(&events, vb_core::ids::RunId::new(1), StepIdx::ZERO),
            Some((vb_storage::EventSeq::new(3), 1))
        );
        assert_eq!(
            pending_wait_schedule_for_step(&events, vb_core::ids::RunId::new(2), StepIdx::ZERO),
            None
        );
    }
}
