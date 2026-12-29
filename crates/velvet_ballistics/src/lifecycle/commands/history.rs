//! A contiguous single-run history and the position of its next command.
use super::super::current_attempt;
use super::{AnswerValue, JournalCommand, LifecycleResult, answer::answer_slot};
use vb_core::workflow::LifecycleState;
use vb_core::{RunId, UtcTimestamp, errors::CoreError};
use vb_storage::{AcceptedArtifact, EventSeq, JournalEvent as E, latest_lifecycle_event};

pub(super) struct History<'a> {
    run: RunId,
    seq: EventSeq,
    timestamp: UtcTimestamp,
    latest: Option<&'a E>,
    events: &'a [E],
}

impl<'a> History<'a> {
    pub(super) fn read(
        run: RunId,
        events: &'a [E],
        timestamp: UtcTimestamp,
    ) -> LifecycleResult<Self> {
        let corrupt = |context: &str| CoreError::ReplayCorruption {
            code: CoreError::REPLAY_CORRUPTION_CODE,
            context: context.into(),
            timestamp,
            bead_id: Some(run),
        };
        if events
            .iter()
            .enumerate()
            .any(|(i, event)| event.run_id() != run || usize::try_from(event.seq().get()) != Ok(i))
        {
            return Err(corrupt("lifecycle history run or sequence mismatch"));
        }
        let latest = latest_lifecycle_event(events);
        let seq = u64::try_from(events.len()).map_err(|_| corrupt("journal sequence overflow"))?;
        Ok(Self {
            run,
            seq: EventSeq::new(seq),
            timestamp,
            latest,
            events,
        })
    }

    pub(super) fn state(&self) -> LifecycleState {
        self.latest
            .map_or(LifecycleState::Pending, vb_storage::event_to_lifecycle)
    }

    pub(super) fn event(&self, command: JournalCommand<'_>) -> LifecycleResult<E> {
        match command {
            JournalCommand::Cancel => Ok(E::RunCancelled {
                run: self.run,
                seq: self.seq,
                attempt: current_attempt(self.events),
                reason: None,
            }),
            JournalCommand::Resume => Ok(E::RunResumed {
                run: self.run,
                seq: self.seq,
                timestamp: self.timestamp,
            }),
            JournalCommand::Retry => Ok(E::RunRetried {
                run: self.run,
                seq: self.seq,
                timestamp: self.timestamp,
            }),
            JournalCommand::Answer {
                artifact,
                boundary_seq,
                value,
            } => self.answer(artifact, boundary_seq, value),
        }
    }

    // Active alone cannot distinguish a replayed answer from an unrelated request.
    pub(super) fn already_answered(&self, boundary: EventSeq) -> bool {
        matches!(self.latest, Some(E::RunAnswered { .. }))
            && matches!(self.events.iter().rev().find(|event| matches!(event, E::AskScheduledEvent { .. })),
                Some(E::AskScheduledEvent { seq, .. }) if *seq == boundary)
    }

    fn answer(
        &self,
        artifact: &AcceptedArtifact,
        boundary: EventSeq,
        value: AnswerValue,
    ) -> LifecycleResult<E> {
        let slot_idx =
            answer_slot(self.events, self.latest, artifact, boundary).map_err(|reason| {
                CoreError::LifecycleStaleRequest {
                    code: CoreError::LIFECYCLE_STALE_REQUEST_CODE,
                    context: format!("{reason:?}"),
                    timestamp: self.timestamp,
                    bead_id: Some(self.run),
                    command: Some("answer"),
                }
            })?;
        Ok(E::RunAnswered {
            run: self.run,
            seq: self.seq,
            slot_idx,
            answer: value.into(),
            timestamp: self.timestamp,
        })
    }
}
