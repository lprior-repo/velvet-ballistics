#![forbid(unsafe_code)]

use vb_core::UtcTimestamp;
use vb_core::errors::CoreError;
use vb_core::ids::RunId;
use vb_core::value::ConstValue;
use vb_core::workflow::{LifecycleCommand, LifecycleState, check_lifecycle_transition};
use vb_storage::{AcceptedArtifact, EventSeq, FjallJournal, JournalEvent};

use super::LifecycleResult;
use history::History;

mod answer;
mod history;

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
        let history = History::read(run, events, timestamp)?;
        let state = history.state();
        let (command, name) = self.transition();
        if let Self::Answer { boundary_seq, .. } = self
            && history.already_answered(boundary_seq)
        {
            return Err(duplicate(run, timestamp, name, "run already answered"));
        }
        if !check_lifecycle_transition(state, command) {
            return Err(self.refusal(run, state, name, timestamp));
        }
        history.event(self)
    }

    fn transition(self) -> (LifecycleCommand, &'static str) {
        match self {
            Self::Cancel => (LifecycleCommand::Cancel, "cancel"),
            Self::Resume => (LifecycleCommand::Resume, "resume"),
            Self::Retry => (LifecycleCommand::Retry, "retry"),
            Self::Answer { .. } => (LifecycleCommand::Answer, "answer"),
        }
    }

    fn refusal_context(self, state: LifecycleState, name: &str) -> String {
        if matches!((self, state), (Self::Resume, LifecycleState::Cancelled)) {
            "run was cancelled and cannot be resumed".to_owned()
        } else if matches!(self, Self::Cancel) && state.is_terminal() {
            format!("run already in terminal state {state:?}")
        } else {
            format!("{name} not valid from {state:?} state")
        }
    }

    fn refusal(
        self,
        run: RunId,
        state: LifecycleState,
        name: &'static str,
        timestamp: UtcTimestamp,
    ) -> CoreError {
        let repeated = match (self, state) {
            (Self::Cancel, LifecycleState::Cancelled) => Some("run already cancelled"),
            (Self::Resume, LifecycleState::Active) => Some("run already active"),
            (Self::Retry, LifecycleState::Active) => Some("run already retried"),
            (Self::Answer { .. }, LifecycleState::Completed) => Some("run already answered"),
            _ => None,
        };
        if let Some(context) = repeated {
            return duplicate(run, timestamp, name, context);
        }
        self.transition_error(run, state, name, timestamp)
    }

    fn transition_error(
        self,
        run: RunId,
        state: LifecycleState,
        name: &'static str,
        timestamp: UtcTimestamp,
    ) -> CoreError {
        let context = self.refusal_context(state, name);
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

fn duplicate(run: RunId, timestamp: UtcTimestamp, name: &'static str, context: &str) -> CoreError {
    CoreError::LifecycleDuplicateRequest {
        code: CoreError::LIFECYCLE_DUPLICATE_REQUEST_CODE,
        context: context.into(),
        timestamp,
        bead_id: Some(run),
        command: Some(name),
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
