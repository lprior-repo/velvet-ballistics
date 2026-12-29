#![forbid(unsafe_code)]

use vb_core::UtcTimestamp;
use vb_core::errors::CoreError;
use vb_core::ids::{RunId, SlotIdx};
use vb_core::value::ConstValue;
use vb_core::workflow::{LifecycleCommand, LifecycleState, check_lifecycle_transition};
use vb_storage::{AcceptedArtifact, EventSeq, FjallJournal, JournalEvent, latest_lifecycle_event};

use super::LifecycleResult;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnswerValue {
    Null,
    Bool(bool),
    I64(i64),
    F64(vb_core::FiniteF64),
}

impl From<AnswerValue> for ConstValue {
    fn from(value: AnswerValue) -> Self {
        match value {
            AnswerValue::Null => Self::Null,
            AnswerValue::Bool(v) => Self::Bool(v),
            AnswerValue::I64(v) => Self::I64(v),
            AnswerValue::F64(v) => Self::F64(v),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum JournalCommand<'a> {
    Cancel,
    Resume,
    Retry,
    Answer {
        artifact: &'a AcceptedArtifact,
        boundary_seq: EventSeq,
        value: AnswerValue,
    },
}

#[derive(Debug)]
enum AnswerRefusal {
    NotAsk,
    Resolved,
    StaleBoundary,
    MissingAdmission,
    ForeignWorkflow,
    InvalidArtifact,
    InvalidStep,
    InvalidHistory,
}

fn answer_slot(
    events: &[JournalEvent],
    latest: Option<&JournalEvent>,
    artifact: &AcceptedArtifact,
    boundary_seq: EventSeq,
) -> Result<SlotIdx, AnswerRefusal> {
    use AnswerRefusal as R;
    use JournalEvent as E;
    let (step, seq) = match latest {
        Some(E::AskScheduledEvent {
            step, seq, attempt, ..
        }) if *attempt != 0 => (*step, *seq),
        Some(E::AskAnsweredEvent { .. }) => return Err(R::Resolved),
        _ => return Err(R::NotAsk),
    };
    if seq != boundary_seq {
        return Err(R::StaleBoundary);
    }
    let [E::RunAccepted { workflow, .. }, admission, rest @ ..] = events else {
        return Err(R::MissingAdmission);
    };
    let (digest, pin, policy) = match admission {
        E::RunAdmission {
            artifact_digest,
            policy_pin,
            policy,
            ..
        }
        | E::RunAdmissionBudget {
            artifact_digest,
            policy_pin,
            policy,
            ..
        } => (*artifact_digest, *policy_pin, *policy),
        _ => return Err(R::MissingAdmission),
    };
    if *workflow != artifact.source_digest
        || digest != artifact.digest
        || pin != vb_storage::RunPolicyPin::Pinned(artifact.policy_digest)
    {
        return Err(R::ForeignWorkflow);
    }
    if rest.iter().any(|event| {
        matches!(
            event,
            E::RunAccepted { .. }
                | E::RunAdmission { .. }
                | E::RunAdmissionBudget { .. }
                | E::RunFinished { .. }
                | E::RunAnswered { .. }
                | E::RunKilled { .. }
        )
    }) {
        return Err(R::InvalidHistory);
    }
    let plan = vb_storage::admission::verify_accepted_artifact_for_policy(artifact, policy)
        .map_err(|_| R::InvalidArtifact)?;
    let (_, slot, _) = plan.ask_resume(step).ok_or(R::InvalidStep)?;
    Ok(slot)
}

impl JournalCommand<'_> {
    pub fn apply_with_clock(
        self,
        run: RunId,
        journal: &FjallJournal,
        now: impl Fn() -> UtcTimestamp,
    ) -> LifecycleResult<()> {
        let events =
            journal
                .lifecycle_events(run)
                .map_err(|error| CoreError::ReplayCorruption {
                    code: CoreError::REPLAY_CORRUPTION_CODE,
                    context: format!("failed to read events for run {run:?}: {error}"),
                    timestamp: now(),
                    bead_id: Some(run),
                })?;
        self.execute(run, &events, now(), |event| journal.append_strict(event))?;
        Ok(())
    }

    pub fn execute(
        self,
        run: RunId,
        events: &[JournalEvent],
        timestamp: UtcTimestamp,
        append: impl FnOnce(&JournalEvent) -> Result<(), vb_storage::JournalError>,
    ) -> LifecycleResult<JournalEvent> {
        let event = self.decide(run, events, timestamp)?;
        append(&event).map_err(|error| CoreError::JournalWriteFailure {
            code: CoreError::JOURNAL_WRITE_FAILURE_CODE,
            context: error.to_string(),
            timestamp,
            bead_id: Some(run),
        })?;
        Ok(event)
    }

    pub fn decide(
        self,
        run: RunId,
        events: &[JournalEvent],
        timestamp: UtcTimestamp,
    ) -> LifecycleResult<JournalEvent> {
        if events
            .iter()
            .enumerate()
            .any(|(i, event)| event.run_id() != run || usize::try_from(event.seq().get()) != Ok(i))
        {
            return Err(CoreError::ReplayCorruption {
                code: CoreError::REPLAY_CORRUPTION_CODE,
                context: "lifecycle history run or sequence mismatch".into(),
                timestamp,
                bead_id: Some(run),
            });
        }
        let latest = latest_lifecycle_event(events);
        let state = latest.map_or(LifecycleState::Pending, vb_storage::event_to_lifecycle);
        let seq = EventSeq::new(u64::try_from(events.len()).map_err(|_| {
            CoreError::ReplayCorruption {
                code: CoreError::REPLAY_CORRUPTION_CODE,
                context: "journal sequence overflow".into(),
                timestamp,
                bead_id: Some(run),
            }
        })?);
        let (command, name) = match self {
            Self::Cancel => (LifecycleCommand::Cancel, "cancel"),
            Self::Resume => (LifecycleCommand::Resume, "resume"),
            Self::Retry => (LifecycleCommand::Retry, "retry"),
            Self::Answer { .. } => (LifecycleCommand::Answer, "answer"),
        };
        // Active alone cannot distinguish a replayed answer from an unrelated
        // request. Only the Ask consumed by this answer is a duplicate.
        if let Self::Answer { boundary_seq, .. } = self
            && matches!(latest, Some(JournalEvent::RunAnswered { .. }))
            && matches!(events.iter().rev().find(|event| matches!(event, JournalEvent::AskScheduledEvent { .. })),
                Some(JournalEvent::AskScheduledEvent { seq, .. }) if *seq == boundary_seq)
        {
            return Err(CoreError::LifecycleDuplicateRequest {
                code: CoreError::LIFECYCLE_DUPLICATE_REQUEST_CODE,
                context: "run already answered".into(),
                timestamp,
                bead_id: Some(run),
                command: Some(name),
            });
        }
        if !check_lifecycle_transition(state, command) {
            return Err(self.refusal(run, state, name, timestamp));
        }
        Ok(match self {
            Self::Cancel => JournalEvent::RunCancelled {
                run,
                seq,
                attempt: super::current_attempt(events),
                reason: None,
            },
            Self::Resume => JournalEvent::RunResumed {
                run,
                seq,
                timestamp,
            },
            Self::Retry => JournalEvent::RunRetried {
                run,
                seq,
                timestamp,
            },
            Self::Answer {
                artifact,
                boundary_seq,
                value,
            } => JournalEvent::RunAnswered {
                run,
                seq,
                slot_idx: answer_slot(events, latest, artifact, boundary_seq).map_err(
                    |reason| CoreError::LifecycleStaleRequest {
                        code: CoreError::LIFECYCLE_STALE_REQUEST_CODE,
                        context: format!("{reason:?}"),
                        timestamp,
                        bead_id: Some(run),
                        command: Some("answer"),
                    },
                )?,
                answer: value.into(),
                timestamp,
            },
        })
    }

    fn refusal(
        self,
        run: RunId,
        state: LifecycleState,
        name: &'static str,
        timestamp: UtcTimestamp,
    ) -> CoreError {
        let duplicate = match (self, state) {
            (Self::Cancel, LifecycleState::Cancelled) => Some("run already cancelled"),
            (Self::Resume, LifecycleState::Active) => Some("run already active"),
            (Self::Retry, LifecycleState::Active) => Some("run already retried"),
            (Self::Answer { .. }, LifecycleState::Completed) => Some("run already answered"),
            _ => None,
        };
        if let Some(context) = duplicate {
            return CoreError::LifecycleDuplicateRequest {
                code: CoreError::LIFECYCLE_DUPLICATE_REQUEST_CODE,
                context: context.into(),
                timestamp,
                bead_id: Some(run),
                command: Some(name),
            };
        }
        let context = if matches!((self, state), (Self::Resume, LifecycleState::Cancelled)) {
            "run was cancelled and cannot be resumed".to_owned()
        } else if matches!(self, Self::Cancel) && state.is_terminal() {
            format!("run already in terminal state {state:?}")
        } else {
            format!("{name} not valid from {state:?} state")
        };
        if state.is_terminal()
            || matches!(self, Self::Answer { .. }) && state != LifecycleState::Pending
        {
            CoreError::LifecycleStaleRequest {
                code: CoreError::LIFECYCLE_STALE_REQUEST_CODE,
                context,
                timestamp,
                bead_id: Some(run),
                command: Some(name),
            }
        } else {
            CoreError::LifecycleInvalidTransition {
                code: CoreError::LIFECYCLE_INVALID_TRANSITION_CODE,
                context,
                timestamp,
                bead_id: Some(run),
                command: Some(name),
            }
        }
    }
}

pub fn cancel(run: RunId, journal: &FjallJournal) -> LifecycleResult<()> {
    JournalCommand::Cancel.apply_with_clock(run, journal, UtcTimestamp::now)
}

pub fn resume(run: RunId, journal: &FjallJournal) -> LifecycleResult<()> {
    resume_with_clock(run, journal, UtcTimestamp::now)
}

pub fn resume_with_clock(
    run: RunId,
    journal: &FjallJournal,
    now: impl Fn() -> UtcTimestamp,
) -> LifecycleResult<()> {
    JournalCommand::Resume.apply_with_clock(run, journal, now)
}

pub fn retry(run: RunId, journal: &FjallJournal) -> LifecycleResult<()> {
    JournalCommand::Retry.apply_with_clock(run, journal, UtcTimestamp::now)
}

pub fn answer(
    run: RunId,
    artifact: &AcceptedArtifact,
    boundary_seq: EventSeq,
    value: AnswerValue,
    journal: &FjallJournal,
) -> LifecycleResult<()> {
    JournalCommand::Answer {
        artifact,
        boundary_seq,
        value,
    }
    .apply_with_clock(run, journal, UtcTimestamp::now)
}
