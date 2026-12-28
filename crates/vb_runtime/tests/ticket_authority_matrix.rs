#![forbid(unsafe_code)]
use proptest::test_runner::TestCaseError;
use std::sync::Arc;
use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionOutputReady, ActionTicket, RetryPolicy as VbRetryPolicy,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ActionId, ConstIdx, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_runtime::RuntimeError;
use vb_runtime::journal::VolatileRuntimeJournal;
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};
type TestResult<T> = Result<T, TestCaseError>;

fn make_contract(id: u16, name: &str) -> TestResult<vb_core::action::ActionContract> {
    Ok(vb_core::action::ActionContract {
        id: ActionId::new(id),
        name: vb_core::action::ActionName::new(name)?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        idempotency: vb_core::action::Idempotency::DeterministicPure,
        side_effect: vb_core::action::SideEffect::None,
        retry_safety: vb_core::action::RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

fn setconst_do_workflow(action_id: u16) -> TestResult<CompiledWorkflow> {
    let set = node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let do_node = node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(action_id),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let finish = node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("setconst-do"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([set, do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(42)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    })
    .map_err(|e| TestCaseError::fail(format!("workflow must compile: {e}")))
}

fn non_retryable_failure() -> ActionFailure {
    ActionFailure {
        retry_policy: VbRetryPolicy::NonRetryable,
        code: ActionFailureCode::Timeout,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}
#[derive(Clone, Copy, Debug)]
enum Tamper {
    MissingRun,
    OtherRun,
    Step,
    Action,
    ZeroAttempt,
    FutureAttempt,
    ZeroCapacity,
    Capacity,
    Key,
    Sequence,
}
const CASES: [Tamper; 10] = [
    Tamper::MissingRun,
    Tamper::OtherRun,
    Tamper::Step,
    Tamper::Action,
    Tamper::ZeroAttempt,
    Tamper::FutureAttempt,
    Tamper::ZeroCapacity,
    Tamper::Capacity,
    Tamper::Key,
    Tamper::Sequence,
];
#[derive(Clone, Copy, Debug)]
enum Delivery {
    Completion,
    Failure,
}
fn submit(shard: &mut Shard, run: RunId) -> TestResult<ActionTicket> {
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow: setconst_do_workflow(0)?,
        caps: CapabilitySet::empty(),
        action_contracts: Box::from([make_contract(0, "valid")?]),
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    shard
        .pending_action_get(run)
        .ok_or_else(|| TestCaseError::fail("missing issued ticket"))
}
fn corrupted(mut ticket: ActionTicket, case: Tamper, other: RunId) -> TestResult<ActionTicket> {
    match case {
        Tamper::MissingRun => ticket.run = RunId::new(99999),
        Tamper::OtherRun => ticket.run = other,
        Tamper::Step => ticket.step = StepIdx::new(99),
        Tamper::Action => ticket.action = ActionId::new(99),
        Tamper::ZeroAttempt => ticket.attempt = 0,
        Tamper::FutureAttempt => {
            ticket.attempt = ticket
                .attempt
                .checked_add(1)
                .ok_or_else(|| TestCaseError::fail("attempt overflow"))?
        }
        Tamper::ZeroCapacity => ticket.capacity = 0,
        Tamper::Capacity => {
            ticket.capacity = ticket
                .capacity
                .checked_add(1)
                .ok_or_else(|| TestCaseError::fail("capacity overflow"))?
        }
        Tamper::Key => ticket.idempotency_key ^= 1,
        Tamper::Sequence => {
            ticket.seq = SeqNo::new(
                ticket
                    .seq
                    .get()
                    .checked_add(1)
                    .ok_or_else(|| TestCaseError::fail("sequence overflow"))?,
            );
            ticket.idempotency_key = vb_core::action::compute_step_action_key(
                ticket.run,
                ticket.run_attempt,
                ticket.step,
                ticket.seq,
                ticket.action,
            );
        }
    }
    Ok(ticket)
}
fn check_case(case: Tamper, delivery: Delivery) -> TestResult<()> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            command_queue_capacity: 64,
            trace_capacity: 64,
            step_budget_per_tick: 4,
            max_active_runs: 4,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        },
        journal.clone(),
    )?;
    let run = RunId::new(500);
    let other = RunId::new(501);
    let original = submit(&mut shard, run)?;
    let second = submit(&mut shard, other)?;
    let before = journal.snapshot()?;
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| TestCaseError::fail("missing run before rejection"))?;
    let pc = state.frame.pc();
    let value = *state.frame.read_slot(SlotIdx::ZERO)?;
    let taint = state.frame.read_taint(SlotIdx::ZERO)?;
    let ticket = corrupted(original, case, other)?;
    let command = match delivery {
        Delivery::Completion => ShardCommand::ActionCompleted {
            ticket,
            output: ActionOutputReady {
                output_slot: SlotIdx::new(1),
                value: SlotValue::I64(100),
                taint: Taint::Clean,
                encoded_len: 3,
            },
        },
        Delivery::Failure => ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        },
    };
    shard.enqueue(command)?;
    let expected = match case {
        Tamper::MissingRun => RuntimeError::RunNotFound,
        _ => RuntimeError::InvalidActionCompletion,
    };
    proptest::prop_assert_eq!(shard.tick(), Err(expected), "{:?} via {:?}", case, delivery);
    proptest::prop_assert_eq!(journal.snapshot()?, before, "{:?} via {:?}", case, delivery);
    proptest::prop_assert_eq!(shard.pending_action_get(run), Some(original));
    proptest::prop_assert_eq!(shard.pending_action_get(other), Some(second));
    let state = shard
        .run_state_get(run)
        .ok_or_else(|| TestCaseError::fail("missing run after rejection"))?;
    proptest::prop_assert_eq!(state.frame.pc(), pc);
    proptest::prop_assert_eq!(state.frame.read_slot(SlotIdx::ZERO)?, &value);
    proptest::prop_assert_eq!(state.frame.read_taint(SlotIdx::ZERO)?, taint);
    Ok(())
}
#[test]
fn completion_rejects_tampering_without_journal_or_run_mutation() -> TestResult<()> {
    for case in CASES {
        check_case(case, Delivery::Completion)?;
    }
    Ok(())
}
#[test]
fn failure_rejects_tampering_without_journal_or_run_mutation() -> TestResult<()> {
    for case in CASES {
        check_case(case, Delivery::Failure)?;
    }
    Ok(())
}
