//! Reference replay model.
//!
//! This is the canonical reference implementation for journal replay.
//! Use this to verify replay correctness.

use std::collections::BTreeMap;
use vb_core::{RunId, StepIdx};
use vb_storage::JournalEvent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayPhase {
    Replay,
    Live,
}

#[derive(Debug, Clone)]
pub struct ReplayState {
    pub phase: ReplayPhase,
    pub last_applied_event_index: usize,
    pub events: Vec<JournalEvent>,
}

impl ReplayState {
    pub fn new(events: Vec<JournalEvent>) -> Self {
        ReplayState {
            phase: ReplayPhase::Replay,
            last_applied_event_index: 0,
            events,
        }
    }

    pub fn replay_next(&mut self) -> Option<JournalEvent> {
        let event = self.events.get(self.last_applied_event_index)?.clone();
        self.last_applied_event_index = self.last_applied_event_index.checked_add(1)?;
        Some(event)
    }

    pub fn is_replay_complete(&self) -> bool {
        self.last_applied_event_index >= self.events.len()
    }

    pub fn transition_to_live(&mut self) {
        self.phase = ReplayPhase::Live;
    }
}

#[derive(Default)]
pub struct ReplayModel;

impl ReplayModel {
    pub fn new() -> Self {
        ReplayModel
    }

    pub fn validate_journal_before_dispatch(
        events: &[JournalEvent],
        run_id: RunId,
    ) -> Vec<ReplayError> {
        let mut errors = Vec::new();

        for event in events {
            match event {
                JournalEvent::ActionScheduled { run, .. }
                | JournalEvent::ActionScheduledTicket { run, .. }
                    if *run != run_id =>
                {
                    errors.push(ReplayError::WrongRun {
                        expected: run_id,
                        got: *run,
                    });
                }
                _ => {}
            }
        }

        errors
    }

    pub fn check_no_duplicate_non_idempotent(events: &[JournalEvent]) -> Vec<ReplayError> {
        let mut errors = Vec::new();
        let mut seen_actions: Vec<(RunId, StepIdx, u16)> = Vec::new();

        for event in events {
            let key = match event {
                JournalEvent::ActionCompletedEvent {
                    run, step, attempt, ..
                } => Some((*run, *step, *attempt)),
                JournalEvent::ActionCompletedEnvelope { run, ticket, .. } => {
                    Some((*run, ticket.step, ticket.attempt))
                }
                _ => None,
            };
            if let Some(key) = key {
                if seen_actions.contains(&key) {
                    errors.push(ReplayError::DuplicateNonIdempotentEffect {
                        run: key.0,
                        step: key.1,
                        attempt: key.2,
                    });
                }
                seen_actions.push(key);
            }
        }

        errors
    }

    pub fn check_stale_completion_rejected(
        events: &[JournalEvent],
        run_id: RunId,
    ) -> Vec<ReplayError> {
        let mut errors = Vec::new();
        let mut latest_step_attempt: BTreeMap<StepIdx, u16> = BTreeMap::new();

        for (i, event) in events.iter().enumerate() {
            match event {
                JournalEvent::ActionScheduled {
                    run, step, attempt, ..
                } if *run == run_id => {
                    let latest = latest_step_attempt.entry(*step).or_insert(0);
                    if *attempt > *latest {
                        *latest = *attempt;
                    }
                }
                JournalEvent::ActionScheduledTicket { run, ticket, .. } if *run == run_id => {
                    let latest = latest_step_attempt.entry(ticket.step).or_insert(0);
                    if ticket.attempt > *latest {
                        *latest = ticket.attempt;
                    }
                }
                JournalEvent::ActionCompletedEvent {
                    run, step, attempt, ..
                } if *run == run_id => {
                    let latest = latest_step_attempt.entry(*step).or_insert(0);
                    if *attempt < *latest {
                        errors.push(ReplayError::StaleCompletion { event_index: i });
                    } else {
                        *latest = *attempt;
                    }
                }
                JournalEvent::ActionCompletedEnvelope { run, ticket, .. } if *run == run_id => {
                    let latest = latest_step_attempt.entry(ticket.step).or_insert(0);
                    if ticket.attempt < *latest {
                        errors.push(ReplayError::StaleCompletion { event_index: i });
                    } else {
                        *latest = ticket.attempt;
                    }
                }
                _ => {}
            }
        }

        errors
    }

    pub fn snapshot_plus_tail_equals_full(
        snapshot_events: &[JournalEvent],
        tail_events: &[JournalEvent],
        full_journal: &[JournalEvent],
    ) -> bool {
        full_journal
            .split_at_checked(snapshot_events.len())
            .is_some_and(|(prefix, tail)| prefix == snapshot_events && tail == tail_events)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    WrongRun {
        expected: RunId,
        got: RunId,
    },
    DuplicateNonIdempotentEffect {
        run: RunId,
        step: StepIdx,
        attempt: u16,
    },
    StaleCompletion {
        event_index: usize,
    },
    JournalBeforeDispatchViolation {
        event_index: usize,
    },
}
