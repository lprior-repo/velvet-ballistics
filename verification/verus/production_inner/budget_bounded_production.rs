//      serde derives for `AggregateResourceBudget` at `crates/vb_core/src/budget/aggregate.rs:10` are NOT re-included.
// DRIFT POLICY: This file MUST be regenerated from
//   - `WholeWorkflowBudget`                  <- crates/vb_core/src/budget/compute.rs:17-49
// Production `crates/vb_core/src/budget/compute.rs:17-49`
//   - `WholeWorkflowBudget::compute`         <- crates/vb_core/src/budget/compute.rs:54-60
// Production `crates/vb_core/src/budget/compute.rs:54-60`
//   - `BoundednessPolicy`                    <- crates/vb_core/src/budget/validate.rs:6-30
// Production `crates/vb_core/src/budget/validate.rs:6-30`
//   - `BoundednessPolicy::validate`          <- crates/vb_core/src/budget/validate.rs:59-118
// Production `crates/vb_core/src/budget/validate.rs:59-118`
//   - `BudgetError`                          <- crates/vb_core/src/budget/validate_error.rs:7-54
//   - `AggregateResourceBudget`              <- crates/vb_core/src/budget/aggregate.rs:10-38
// Production `crates/vb_core/src/budget/aggregate.rs:10-38`
//   - `AggregateResourceBudget::from_workflow`  <- crates/vb_core/src/budget/aggregate_validate.rs:10-20
//   - `AggregateResourceBudget::from_whole_workflow_budget`
//                                            <- crates/vb_core/src/budget/aggregate_validate.rs:22-56
// Production `crates/vb_core/src/budget/aggregate_validate.rs:22-56`
//   - `AggregateResourceCapacity`            <- crates/vb_core/src/budget/aggregate.rs:42-68
// Production `crates/vb_core/src/budget/aggregate.rs:42-68`
//   - `AggregateResourceUsage`               <- crates/vb_core/src/budget/aggregate.rs:72-96
// Production `crates/vb_core/src/budget/aggregate.rs:72-96`
//   - `AggregateResourceUsage::try_add_budget`
//                                            <- crates/vb_core/src/budget/usage_arith.rs:8-122
// Production `crates/vb_core/src/budget/usage_arith.rs:8-122`
//   - `AggregateResourceUsage::try_subtract_budget`
//                                            <- crates/vb_core/src/budget/usage_arith.rs:124-238
// Production `crates/vb_core/src/budget/usage_arith.rs:124-238`
//   - `AggregateResourceUsage::fits_within`   <- crates/vb_core/src/budget/usage.rs:9-138
// Production `crates/vb_core/src/budget/usage.rs:9-138`
//   - `AggregateResourceUsage::check_policy` <- crates/vb_core/src/budget/usage.rs:140-231
// Production `crates/vb_core/src/budget/usage.rs:140-231`
//   - `validate_aggregate_budget`            <- crates/vb_core/src/budget/aggregate_validate.rs:108-242
// Production `crates/vb_core/src/budget/aggregate_validate.rs:108-242`
//   - `validate_step_ceilings`               <- crates/vb_core/src/budget.rs:22-50
//   - `add_dim`, `sub_dim`                   <- crates/vb_core/src/budget.rs:52-70
// Production `crates/vb_core/src/budget.rs:52-70`
//   - `count_total_steps`                    <- crates/vb_core/src/budget/loop_body.rs:11-17
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]


// Mirror of `RunId` (u64 newtype) at `crates/vb_core/src/ids/mod.rs:59`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct RunId(pub u64);

impl RunId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

// Mirror of `StepIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:49`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct StepIdx(pub u16);

impl StepIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// Mirror of `SlotIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:50`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct SlotIdx(pub u16);

impl SlotIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// `crates/vb_core/src/workflow/node_kind.rs:12-153` has 34 variants. The

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
pub enum CompiledNodeKind {
    Nop,
    Do {
        action: u16,
        input: SlotIdx,
    },
    ForEachStart {
        input: SlotIdx,
        item_slot: SlotIdx,
        limit: u32,
        body: StepIdx,
        done: StepIdx,
    },
    CollectStart {
        source: SlotIdx,
        limit: u32,
        page_size: u32,
        body: StepIdx,
        done: StepIdx,
    },
    RepeatStart {
        max_attempts: u16,
        body: StepIdx,
        done: StepIdx,
    },
    Jump {
        target: StepIdx,
    },
    Choose {
        otherwise: Option<StepIdx>,
    },
    ChooseSlot {
        otherwise: Option<StepIdx>,
    },
    Finish,
    WaitUntil,
    WaitEvent,
    Ask,
    Other,
}

// ResourceContract — mirror of `crates/vb_core/src/workflow/resource_contract.rs:6-25`

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ResourceContract {
    pub max_steps: u16,
    pub max_slots: u16,
    pub max_constants: u16,
    pub max_accessors: u16,
    pub max_expressions: u16,
    pub max_expr_stack: u8,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_input_bytes: u32,
    pub max_output_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_ipc_payload_bytes: u32,
    pub max_retry_attempts: u16,
    pub max_fanout: u16,
    pub max_collect_items: u32,
    pub max_queue_depth: u32,
    pub max_journal_batch_bytes: u32,
    pub allows_secret_results: bool,
}

// Mirror of `crates/vb_core/src/budget/compute.rs:17-49`. Every field name, type,

// `crates/vb_core/src/budget/compute.rs:17-49`. Field-by-field copy of the
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct WholeWorkflowBudget {
    pub max_total_steps: u64,
    pub max_total_slots: u64,
    pub max_fanout: u16,
    pub max_nesting_depth: u16,
    pub max_steps_executable: u32,
    pub max_action_tickets: u32,
    pub max_parallel_in_flight: u16,
    pub max_retries_per_action: u16,
    pub max_gather_pages: u32,
    pub max_gather_items: u32,
    pub max_for_each_iterations: u32,
    pub max_together_branches: u16,
    pub max_repeat_attempts: u16,
    pub max_run_time_seconds: u64,
    pub max_result_bytes: u32,
    pub max_total_slots_written: u32,
    pub max_timer_entries: u32,
    pub max_trace_events: u64,
    pub max_journal_batch_bytes: u32,
    pub max_queue_depth: u32,
    pub max_ipc_payload_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u32,
    pub max_open_gates: u32,
    pub max_signal_subscriptions: u32,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

impl WholeWorkflowBudget {
    // `crates/vb_core/src/budget/compute.rs:54-60`. Body skipped by Verus;
    #[verifier::external]
    pub fn compute(
        _nodes: &[super::workflow::CompiledNode],
        _entry: StepIdx,
        _contract: &ResourceContract,
    ) -> Result<Self, super::workflow::WorkflowError> {
        loop {}
    }
}

// Mirror of `crates/vb_core/src/budget/validate.rs:6-30`.

// `crates/vb_core/src/budget/validate.rs:6-30`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct BoundednessPolicy {
    pub max_total_steps: u64,
    pub max_total_slots: u64,
    pub max_fanout: u16,
    pub max_nesting_depth: u16,
    pub absolute_max_action_tickets: u32,
    pub absolute_max_parallel: u16,
    pub absolute_max_run_time_seconds: u64,
    pub absolute_max_result_bytes: u32,
    pub absolute_max_steps_executable: u32,
    pub absolute_max_timer_entries: u32,
    pub absolute_max_trace_events: u64,
    pub absolute_max_journal_batch_bytes: u32,
    pub absolute_max_queue_depth: u32,
    pub absolute_max_ipc_payload_bytes: u32,
    pub absolute_max_blob_bytes: u64,
    pub absolute_max_input_bytes: u32,
    pub absolute_max_open_gates: u32,
    pub absolute_max_signal_subscriptions: u32,
    pub absolute_max_incident_emissions: u64,
    pub absolute_max_transitions: u64,
    pub absolute_max_journal_bytes_total: u64,
    pub absolute_max_value_store_entries: u64,
    pub absolute_max_cost_units: u64,
}

impl BoundednessPolicy {
    // `crates/vb_core/src/budget/validate.rs:33-57`. Verus treats this as
    #[allow(non_upper_case_globals)]
    pub const DEFAULT: Self = Self {
        max_total_steps: 1_000_000,
        max_total_slots: 65_535,
        max_fanout: 64,
        max_nesting_depth: 8,
        absolute_max_action_tickets: 100_000,
        absolute_max_parallel: 256,
        absolute_max_run_time_seconds: 2_592_000,
        absolute_max_result_bytes: 262_144,
        absolute_max_steps_executable: 1_000_000,
        absolute_max_timer_entries: 1_000_000,
        absolute_max_trace_events: 1_000_000,
        absolute_max_journal_batch_bytes: 1_048_576,
        absolute_max_queue_depth: 1_024,
        absolute_max_ipc_payload_bytes: 1_048_576,
        absolute_max_blob_bytes: 16_777_216,
        absolute_max_input_bytes: 1_048_576,
        absolute_max_open_gates: 1_000_000,
        absolute_max_signal_subscriptions: 1_000_000,
        absolute_max_incident_emissions: 1_000_000,
        absolute_max_transitions: 10_000_000,
        absolute_max_journal_bytes_total: 1_048_576_000_000,
        absolute_max_value_store_entries: 2_000_000,
        absolute_max_cost_units: 100_000,
    };

    // `crates/vb_core/src/budget/validate.rs:59-118`.
    #[verifier::external]
    pub fn validate(&self, _budget: &WholeWorkflowBudget) -> Result<(), BudgetError> {
        loop {}
    }
}

// Mirror of `crates/vb_core/src/budget/validate_error.rs:7-54`. The full production

// `crates/vb_core/src/budget/validate_error.rs:7-54`. All 23 production variants
#[derive(Clone, Copy)]
pub enum BudgetError {
    TotalStepsExceeded { actual: u64, limit: u64 },
    TotalSlotsExceeded { actual: u64, limit: u64 },
    FanoutExceeded { actual: u16, limit: u16 },
    NestingDepthExceeded { actual: u16, limit: u16 },
    ActionTicketsExceeded { actual: u32, limit: u32 },
    ParallelExceeded { actual: u16, limit: u16 },
    RunTimeExceeded { actual: u64, limit: u64 },
    ResultBytesExceeded { actual: u32, limit: u32 },
    StepsExecutableExceeded { actual: u32, limit: u32 },
    TimerEntriesExceeded { actual: u32, limit: u32 },
    TraceEventsExceeded { actual: u64, limit: u64 },
    JournalBatchBytesExceeded { actual: u32, limit: u32 },
    QueueDepthExceeded { actual: u32, limit: u32 },
    IpcPayloadBytesExceeded { actual: u32, limit: u32 },
    BlobBytesExceeded { actual: u64, limit: u64 },
    InputBytesExceeded { actual: u32, limit: u32 },
    OpenGatesExceeded { actual: u32, limit: u32 },
    SignalSubscriptionsExceeded { actual: u32, limit: u32 },
    IncidentEmissionsExceeded { actual: u64, limit: u64 },
    TransitionsExceeded { actual: u64, limit: u64 },
    JournalBytesTotalExceeded { actual: u64, limit: u64 },
    ValueStoreEntriesExceeded { actual: u64, limit: u64 },
    CostUnitsExceeded { actual: u64, limit: u64 },
}

// Mirror of `crates/vb_core/src/budget/aggregate.rs:10-188`. These types are the

// `crates/vb_core/src/budget/aggregate.rs:10-38`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AggregateResourceBudget {
    pub max_steps_executable: u32,
    pub max_action_tickets: u32,
    pub max_parallel_in_flight: u16,
    pub max_retries_per_action: u16,
    pub max_gather_pages: u32,
    pub max_gather_items: u32,
    pub max_for_each_iterations: u32,
    pub max_together_branches: u16,
    pub max_repeat_attempts: u16,
    pub max_run_time_seconds: u64,
    pub max_result_bytes: u32,
    pub max_total_slots_written: u32,
    pub max_timer_entries: u32,
    pub max_trace_events: u64,
    pub max_queue_depth: u32,
    pub max_journal_batch_bytes: u32,
    pub max_ipc_payload_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u32,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u32,
    pub max_signal_subscriptions: u32,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

// `crates/vb_core/src/budget/aggregate.rs:42-68`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AggregateResourceCapacity {
    pub max_steps_executable: u64,
    pub max_action_tickets: u64,
    pub max_parallel_in_flight: u32,
    pub max_gather_pages: u64,
    pub max_gather_items: u64,
    pub max_result_bytes: u64,
    pub max_total_slots_written: u64,
    pub max_timer_entries: u64,
    pub max_trace_events: u64,
    pub max_active_runs: u64,
    pub max_queue_depth: u64,
    pub max_journal_batch_bytes: u64,
    pub max_ipc_payload_bytes: u64,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u64,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u64,
    pub max_signal_subscriptions: u64,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
    pub tenant_quota_cost_units: u64,
    pub global_quota_cost_units: u64,
}

// `crates/vb_core/src/budget/aggregate.rs:72-96`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct AggregateResourceUsage {
    pub max_steps_executable: u64,
    pub max_action_tickets: u64,
    pub max_parallel_in_flight: u64,
    pub max_gather_pages: u64,
    pub max_gather_items: u64,
    pub max_result_bytes: u64,
    pub max_total_slots_written: u64,
    pub max_timer_entries: u64,
    pub max_trace_events: u64,
    pub max_active_runs: u64,
    pub max_queue_depth: u64,
    pub max_journal_batch_bytes: u64,
    pub max_ipc_payload_bytes: u64,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u64,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_open_gates: u64,
    pub max_signal_subscriptions: u64,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

// Mirror of `crates/vb_core/src/budget/aggregate.rs:156-188`.

// `crates/vb_core/src/budget/aggregate.rs:156-188`. All 9 production discriminants
#[derive(Clone, Copy)]
pub enum AggregateBudgetError {
    PolicyExceeded {
        resource: &'static str,
        actual: u64,
        limit: u64,
    },
    CapacityExceeded {
        resource: &'static str,
        requested: u64,
        available: u64,
    },
    Overflow {
        resource: &'static str,
    },
    Underflow {
        resource: &'static str,
    },
    StepCeilingExceeded {
        requested: u64,
        limit: u64,
    },
    PerTickCeilingExceeded {
        requested: u64,
        limit: u64,
    },
    ReservationNotFound {
        run: RunId,
    },
    WorkflowBudget,
    InvalidCapacity {
        resource: &'static str,
    },
}


// `crates/vb_core/src/budget/compute.rs:54-60`. Body skipped by Verus.
#[verifier::external]
pub fn whole_workflow_budget_compute(
    nodes: &[super::workflow::CompiledNode],
    entry: StepIdx,
    contract: &ResourceContract,
) -> Result<WholeWorkflowBudget, super::workflow::WorkflowError> {
    WholeWorkflowBudget::compute(nodes, entry, contract)
}

// `crates/vb_core/src/budget/validate.rs:59-118`. Body skipped by Verus.
#[verifier::external]
pub fn boundedness_policy_validate(
    policy: &BoundednessPolicy,
    budget: &WholeWorkflowBudget,
) -> Result<(), BudgetError> {
    policy.validate(budget)
}

// `crates/vb_core/src/budget/aggregate_validate.rs:108-242`. Body skipped by Verus.
#[verifier::external]
pub fn validate_aggregate_budget(
    budget: &AggregateResourceBudget,
    policy: &BoundednessPolicy,
) -> Result<(), AggregateBudgetError> {
    let _ = (budget, policy);
    loop {}
}

// `crates/vb_core/src/budget.rs:22-50`. Body is a faithful copy
#[verifier::external]
pub fn validate_step_ceilings(
    budget: &AggregateResourceBudget,
) -> Result<(), AggregateBudgetError> {
    const HARD_MAX_STEP_BUDGET_PER_TICK: u64 = 1_000_000;
    const HARD_MAX_TRANSITIONS_PER_TICK: u64 = 1_000_000;

    if budget.max_step_budget_per_tick == 0 {
        return Err(AggregateBudgetError::StepCeilingExceeded {
            requested: 0,
            limit: HARD_MAX_STEP_BUDGET_PER_TICK,
        });
    }
    if budget.max_step_budget_per_tick > HARD_MAX_STEP_BUDGET_PER_TICK {
        return Err(AggregateBudgetError::StepCeilingExceeded {
            requested: budget.max_step_budget_per_tick,
            limit: HARD_MAX_STEP_BUDGET_PER_TICK,
        });
    }

    if budget.max_transitions_per_tick == 0 {
        return Err(AggregateBudgetError::PerTickCeilingExceeded {
            requested: 0,
            limit: HARD_MAX_TRANSITIONS_PER_TICK,
        });
    }
    if budget.max_transitions_per_tick > HARD_MAX_TRANSITIONS_PER_TICK {
        return Err(AggregateBudgetError::PerTickCeilingExceeded {
            requested: budget.max_transitions_per_tick,
            limit: HARD_MAX_TRANSITIONS_PER_TICK,
        });
    }

    Ok(())
}

// `crates/vb_core/src/budget.rs:52-60`. Pure checked_add — this
#[verifier::external]
pub fn add_dim(
    current: u64,
    requested: u64,
    resource: &'static str,
) -> Result<u64, AggregateBudgetError> {
    current
        .checked_add(requested)
        .ok_or(AggregateBudgetError::Overflow { resource })
}

// `crates/vb_core/src/budget.rs:62-70`. Pure checked_sub — pure
#[verifier::external]
pub fn sub_dim(
    current: u64,
    requested: u64,
    resource: &'static str,
) -> Result<u64, AggregateBudgetError> {
    current
        .checked_sub(requested)
        .ok_or(AggregateBudgetError::Underflow { resource })
}

// `crates/vb_core/src/budget/usage_arith.rs:8-122`.
#[verifier::external]
pub fn aggregate_resource_usage_try_add_budget(
    usage: &AggregateResourceUsage,
    budget: &AggregateResourceBudget,
) -> Result<AggregateResourceUsage, AggregateBudgetError> {
    let _ = (usage, budget);
    loop {}
}

// at `crates/vb_core/src/budget/usage_arith.rs:124-238`.
#[verifier::external]
pub fn aggregate_resource_usage_try_subtract_budget(
    usage: &AggregateResourceUsage,
    budget: &AggregateResourceBudget,
) -> Result<AggregateResourceUsage, AggregateBudgetError> {
    let _ = (usage, budget);
    loop {}
}

// `crates/vb_core/src/budget/usage.rs:9-138`.
#[verifier::external]
pub fn aggregate_resource_usage_fits_within(
    usage: &AggregateResourceUsage,
    capacity: &AggregateResourceCapacity,
) -> Result<(), AggregateBudgetError> {
    let _ = (usage, capacity);
    loop {}
}

// `crates/vb_core/src/budget/usage.rs:140-231`.
#[verifier::external]
pub fn aggregate_resource_usage_check_policy(
    usage: &AggregateResourceUsage,
    policy: &BoundednessPolicy,
) -> Result<(), AggregateBudgetError> {
    let _ = (usage, policy);
    loop {}
}

// `crates/vb_core/src/limits.rs:33`. It has been removed because

pub mod workflow {
    use super::{SlotIdx, StepIdx};

    // `crates/vb_core/src/workflow/node.rs:8-14`. Every field name,
    #[derive(Clone, Copy)]
    pub struct CompiledRetryPolicy {
        pub max_attempts: u16,
        pub delay_ms: u64,
    }

    #[derive(Clone, Copy)]
    pub struct CompiledNode {
        pub retry: Option<CompiledRetryPolicy>,
        pub id: StepIdx,
        pub output: NodeOutput,
        pub routing: NodeRouting,
        pub kind: super::CompiledNodeKind,
    }

    // `crates/vb_core/src/workflow/node.rs:17-20`.
    #[derive(Clone, Copy)]
    pub enum NodeOutput {
        Discard,
        Slot(SlotIdx),
    }

    impl NodeOutput {
        pub const fn slot(self) -> Option<SlotIdx> {
            match self {
                Self::Discard => None,
                Self::Slot(slot) => Some(slot),
            }
        }
    }

    // `crates/vb_core/src/workflow/node.rs:33-36`.
    #[derive(Clone, Copy)]
    pub struct NodeRouting {
        pub next: NodeContinuation,
        pub error: ErrorRouting,
    }

    // `crates/vb_core/src/workflow/node.rs:39-42`.
    #[derive(Clone, Copy)]
    pub enum NodeContinuation {
        End,
        Step(StepIdx),
    }

    impl NodeContinuation {
        pub const fn step(self) -> Option<StepIdx> {
            match self {
                Self::End => None,
                Self::Step(step) => Some(step),
            }
        }
    }

    // `crates/vb_core/src/workflow/node.rs:73-79`.
    #[derive(Clone, Copy)]
    pub enum ErrorRouting {
        None,
        Handler {
            handler: StepIdx,
            error_slot: Option<SlotIdx>,
        },
    }

    impl ErrorRouting {
        pub const fn handler(self) -> Option<StepIdx> {
            match self {
                Self::None => None,
                Self::Handler { handler, .. } => Some(handler),
            }
        }
    }

    // `crates/vb_core/src/workflow/error.rs:11-103`. Restricted to the
    #[derive(Clone, Copy)]
    pub enum WorkflowError {
        EntryOutOfBounds { entry: StepIdx },
        StepOutOfBounds { step: StepIdx },
        StepCountOverflow { actual: u64 },
        DepthOverflow { depth: u16 },
        JumpCycle { step: StepIdx, target: StepIdx },
        EmptyNodes,
        SlotOutOfBounds,
        ConstOutOfBounds,
        NodeIdMismatch { expected: StepIdx, actual: StepIdx },
        Expression,
        ResourceContractExceeded,
        ResourceContractTooLarge,
        EmptyBranchTable,
        UnreachableNode { step: StepIdx },
        BackwardEdge { from: StepIdx, to: StepIdx },
        ImproperLoopNesting { inner: StepIdx, outer_done: StepIdx },
        BudgetPolicyExceeded { detail: &'static str },
        Other,
    }
}

