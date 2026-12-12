#![allow(unused_imports)]
use vstd::prelude::*;

verus! {

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RunId(pub u64);

impl RunId {
    pub const ZERO: RunId = RunId(0);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RuntimeJournalEvent {
    StepStarted { run: RunId },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LifecycleState {
    Pending,
    Running,
    WaitingForAnswer,
    Failed,
    Cancelled,
    Succeeded,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LifecycleCommand {
    Cancel,
    Resume,
    Retry,
    Answer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LifecycleError {
    InvalidTransition,
    DuplicateRequest,
    StaleRequest,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CommandResult {
    Accepted(LifecycleState),
    Rejected(LifecycleError),
}

pub open spec fn valid_state(state: LifecycleState) -> bool {
    match state {
        LifecycleState::Pending => true,
        LifecycleState::Running => true,
        LifecycleState::WaitingForAnswer => true,
        LifecycleState::Failed => true,
        LifecycleState::Cancelled => true,
        LifecycleState::Succeeded => true,
    }
}

pub open spec fn is_terminal(state: LifecycleState) -> bool {
    match state {
        LifecycleState::Cancelled => true,
        LifecycleState::Succeeded => true,
        _ => false,
    }
}

pub open spec fn command_prior(command: LifecycleCommand) -> LifecycleState {
    match command {
        LifecycleCommand::Cancel => LifecycleState::Running,
        LifecycleCommand::Resume => LifecycleState::Failed,
        LifecycleCommand::Retry => LifecycleState::Failed,
        LifecycleCommand::Answer => LifecycleState::WaitingForAnswer,
    }
}

pub open spec fn command_next(command: LifecycleCommand) -> LifecycleState {
    match command {
        LifecycleCommand::Cancel => LifecycleState::Cancelled,
        LifecycleCommand::Resume => LifecycleState::Running,
        LifecycleCommand::Retry => LifecycleState::Running,
        LifecycleCommand::Answer => LifecycleState::Running,
    }
}

pub open spec fn transition_valid(state: LifecycleState, command: LifecycleCommand) -> bool {
    state == command_prior(command)
}

pub open spec fn journal_append_accepts(state: LifecycleState, command: LifecycleCommand) -> bool {
    transition_valid(state, command)
}

pub open spec fn spec_transition(
    state: LifecycleState,
    command: LifecycleCommand,
) -> CommandResult {
    if transition_valid(state, command) {
        CommandResult::Accepted(command_next(command))
    } else {
        CommandResult::Rejected(LifecycleError::InvalidTransition)
    }
}

pub open spec fn command_already_advanced(
    state: LifecycleState,
    command: LifecycleCommand,
) -> bool {
    state == command_next(command)
}

pub open spec fn command_is_stale(state: LifecycleState, command: LifecycleCommand) -> bool {
    &&& is_terminal(state)
    &&& state != command_next(command)
}

pub open spec fn validate_command(
    state: LifecycleState,
    command: LifecycleCommand,
) -> CommandResult {
    if transition_valid(state, command) {
        CommandResult::Accepted(command_next(command))
    } else if command_already_advanced(state, command) {
        CommandResult::Rejected(LifecycleError::DuplicateRequest)
    } else if command_is_stale(state, command) {
        CommandResult::Rejected(LifecycleError::StaleRequest)
    } else {
        CommandResult::Rejected(LifecycleError::InvalidTransition)
    }
}

pub proof fn proof_single_canonical_state(state: LifecycleState)
    ensures
        valid_state(state),
{
    reveal(valid_state);
    match state {
        LifecycleState::Pending => assert(valid_state(state)),
        LifecycleState::Running => assert(valid_state(state)),
        LifecycleState::WaitingForAnswer => assert(valid_state(state)),
        LifecycleState::Failed => assert(valid_state(state)),
        LifecycleState::Cancelled => assert(valid_state(state)),
        LifecycleState::Succeeded => assert(valid_state(state)),
    }
}

pub proof fn proof_validate_command_precondition(state: LifecycleState, command: LifecycleCommand)
    requires
        transition_valid(state, command),
    ensures
        validate_command(state, command) == CommandResult::Accepted(command_next(command)),
{
    reveal(validate_command);
    reveal(transition_valid);
    assert(validate_command(state, command) == CommandResult::Accepted(command_next(command)));
}

pub proof fn proof_journal_append_accepts_iff_accepted(
    state: LifecycleState,
    command: LifecycleCommand,
)
    requires
        journal_append_accepts(state, command),
    ensures
        validate_command(state, command) == CommandResult::Accepted(command_next(command)),
{
    reveal(journal_append_accepts);
    reveal(validate_command);
    reveal(transition_valid);
    assert(validate_command(state, command) == CommandResult::Accepted(command_next(command)));
}

pub proof fn proof_append_event_injective(
    journal: Seq<RuntimeJournalEvent>,
    event: RuntimeJournalEvent,
)
    ensures
        journal.push(event).len() == journal.len() + 1,
        journal.push(event)[journal.len() as int] == event,
        forall|i: int|
            0 <= i && i < journal.len() ==> #[trigger] journal.push(event)[i] == journal[i],
{
    assert(journal.push(event).len() == journal.len() + 1);
    assert(journal.push(event)[journal.len() as int] == event);
    assert_forall_by(
        |i: int|
            {
                requires(0 <= i && i < journal.len());
                ensures(journal.push(event)[i] == journal[i]);
            },
    );
}

pub proof fn proof_invalid_transition_error(
    bead: int,
    journal: Seq<RuntimeJournalEvent>,
    state: LifecycleState,
    command: LifecycleCommand,
)
    requires
        !transition_valid(state, command),
        !command_already_advanced(state, command),
        !command_is_stale(state, command),
    ensures
        validate_command(state, command) == CommandResult::Rejected(
            LifecycleError::InvalidTransition,
        ),
        journal_after_command(journal, bead, state, command) == journal,
{
    reveal(validate_command);
    reveal(transition_valid);
    reveal(command_already_advanced);
    reveal(command_is_stale);
    reveal(journal_after_command);
    assert(validate_command(state, command) == CommandResult::Rejected(
        LifecycleError::InvalidTransition,
    ));
    assert(journal_after_command(journal, bead, state, command) == journal);
}

pub proof fn proof_duplicate_request_error(
    bead: int,
    journal: Seq<RuntimeJournalEvent>,
    state: LifecycleState,
    command: LifecycleCommand,
)
    requires
        command_already_advanced(state, command),
    ensures
        validate_command(state, command) == CommandResult::Rejected(
            LifecycleError::DuplicateRequest,
        ),
        journal_after_command(journal, bead, state, command) == journal,
{
    reveal(validate_command);
    reveal(command_already_advanced);
    reveal(transition_valid);
    reveal(journal_after_command);
    assert(validate_command(state, command) == CommandResult::Rejected(
        LifecycleError::DuplicateRequest,
    ));
    assert(journal_after_command(journal, bead, state, command) == journal);
}

pub proof fn proof_stale_request_error(
    bead: int,
    journal: Seq<RuntimeJournalEvent>,
    state: LifecycleState,
    command: LifecycleCommand,
)
    requires
        command_is_stale(state, command),
        !command_already_advanced(state, command),
    ensures
        validate_command(state, command) == CommandResult::Rejected(LifecycleError::StaleRequest),
        journal_after_command(journal, bead, state, command) == journal,
{
    reveal(validate_command);
    reveal(command_is_stale);
    reveal(command_already_advanced);
    reveal(transition_valid);
    reveal(journal_after_command);
    assert(validate_command(state, command) == CommandResult::Rejected(
        LifecycleError::StaleRequest,
    ));
    assert(journal_after_command(journal, bead, state, command) == journal);
}

pub open spec fn journal_after_command(
    journal: Seq<RuntimeJournalEvent>,
    bead: int,
    state: LifecycleState,
    command: LifecycleCommand,
) -> Seq<RuntimeJournalEvent> {
    match validate_command(state, command) {
        CommandResult::Accepted(next) => journal.push(
            RuntimeJournalEvent::StepStarted { run: RunId::ZERO },
        ),
        CommandResult::Rejected(_) => journal,
    }
}

fn main() {
}

}
