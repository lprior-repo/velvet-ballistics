//! Shared helpers for the VOPR deterministic runtime simulator suites.

use std::error::Error;
use std::num::NonZeroUsize;

use rand::Rng;
use rand::rngs::StdRng;
use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, Idempotency,
    RetryPolicy, RetrySafety, SideEffect,
};
use vb_core::errors::CoreError;
use vb_core::frame::{RunFrame, StepState};
use vb_core::ids::{ActionId, ConstIdx, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNode, CompiledNodeKind,
    CompiledRetryPolicy, CompiledWorkflow, InputSlotKind, ResourceContract, WorkflowParts,
    node as workflow_node,
};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

pub(crate) type SimResult<T> = Result<T, Box<dyn Error>>;

pub(crate) const SEED_COUNT: u64 = 512;

pub(crate) const ALL_TAINTS: [Taint; 5] = [
    Taint::Clean,
    Taint::DerivedFromSecret,
    Taint::Secret,
    Taint::Random,
    Taint::TimeDependent,
];

pub(crate) const NON_CLEAN_TAINTS: [Taint; 4] = [
    Taint::DerivedFromSecret,
    Taint::Secret,
    Taint::Random,
    Taint::TimeDependent,
];

pub(crate) const ALL_STEP_STATES: [StepState; 8] = [
    StepState::Pending,
    StepState::Running,
    StepState::Succeeded,
    StepState::Failed,
    StepState::Skipped,
    StepState::Waiting,
    StepState::Asking,
    StepState::Cancelled,
];

pub(crate) const ALL_IDEMPOTENCY: [Idempotency; 3] = [
    Idempotency::DeterministicPure,
    Idempotency::IdempotentExternal,
    Idempotency::AtLeastOnceExternal,
];

pub(crate) fn ensure(condition: bool, message: String) -> SimResult<()> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

pub(crate) fn sim_shard_count() -> SimResult<NonZeroUsize> {
    NonZeroUsize::new(1).ok_or_else(|| "shard count must be non-zero".into())
}

pub(crate) fn sim_shard_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 32,
        trace_capacity: 64,
        step_budget_per_tick: 16,
        max_active_runs: 8,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    }
}

pub(crate) fn make_action_contract() -> SimResult<ActionContract> {
    let name = ActionName::new("vopr-action")
        .map_err(|err| format!("failed to construct ActionName: {err:?}"))?;
    Ok(ActionContract {
        id: ActionId::new(0),
        name,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

pub(crate) fn make_retryable_action_workflow(
    digest_byte: u8,
    max_attempts: u16,
) -> SimResult<CompiledWorkflow> {
    let mut do_node: CompiledNode = workflow_node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    do_node.retry = Some(CompiledRetryPolicy {
        max_attempts,
        delay_ms: 0,
    });
    let finish_node: CompiledNode = workflow_node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("vopr_retry_action_workflow"),
        digest: WorkflowDigest::from_bytes([digest_byte; 32]),
        nodes: Box::from([do_node, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::Any,
            constraint: CompiledInputConstraint::required(),
        }]),
    };
    CompiledWorkflow::try_from_parts(parts)
        .map_err(|err| format!("failed to build retry workflow: {err:?}").into())
}

pub(crate) fn make_immediate_finish_workflow(digest_byte: u8) -> SimResult<CompiledWorkflow> {
    let set_const = workflow_node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let finish_node = workflow_node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("vopr_immediate_finish"),
        digest: WorkflowDigest::from_bytes([digest_byte; 32]),
        nodes: Box::from([set_const, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    CompiledWorkflow::try_from_parts(parts)
        .map_err(|err| format!("failed to build finish workflow: {err:?}").into())
}

pub(crate) fn make_action_output(value: SlotValue, taint: Taint) -> SimResult<ActionOutputReady> {
    let encoded = postcard::to_allocvec(&value)
        .map_err(|err| format!("failed to encode SlotValue: {err}"))?;
    let encoded_len = u32::try_from(encoded.len())
        .map_err(|err| format!("encoded SlotValue length overflowed u32: {err}"))?;
    Ok(ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint,
        encoded_len,
    })
}

pub(crate) fn make_failure(retry_policy: RetryPolicy, taint: Taint) -> ActionFailure {
    ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy,
        taint,
        detail: None,
        encoded_len: 0,
    }
}

pub(crate) fn tick_ok(runtime: &mut Runtime, context: &str) -> SimResult<()> {
    match runtime.tick_all() {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("{context}: runtime shard unexpectedly halted").into()),
        Err(err) => Err(format!("{context}: unexpected tick_all error: {err:?}").into()),
    }
}

pub(crate) fn taint_rank(taint: Taint) -> u8 {
    match taint {
        Taint::Clean => 0,
        Taint::DerivedFromSecret => 1,
        Taint::Secret => 2,
        Taint::Random => 3,
        Taint::TimeDependent => 4,
        _ => 5,
    }
}

pub(crate) fn pick_taint(rng: &mut StdRng, pool: &[Taint]) -> SimResult<Taint> {
    ensure(!pool.is_empty(), "taint pool must not be empty".to_owned())?;
    let idx = rng.random_range(0..pool.len());
    pool.get(idx)
        .copied()
        .ok_or_else(|| "taint pool index out of bounds".into())
}

pub(crate) fn pick_step_state(rng: &mut StdRng) -> SimResult<StepState> {
    let idx = rng.random_range(0..ALL_STEP_STATES.len());
    ALL_STEP_STATES
        .get(idx)
        .copied()
        .ok_or_else(|| "step state index out of bounds".into())
}

pub(crate) fn apply_frame_step_state(
    frame: &mut RunFrame,
    step: StepIdx,
    target: StepState,
) -> Result<(), CoreError> {
    match target {
        StepState::Pending => frame.mark_pending(step),
        StepState::Running => frame.mark_running(step),
        StepState::Succeeded => frame.mark_succeeded(step),
        StepState::Failed => frame.mark_failed(step),
        StepState::Skipped => frame.mark_skipped(step),
        StepState::Waiting => frame.mark_waiting(step),
        StepState::Asking => frame.mark_asking(step),
        StepState::Cancelled => frame.mark_cancelled(step),
        _ => Err(CoreError::InternalInvariantViolation {
            reason: "unknown_step_state".into(),
        }),
    }
}
