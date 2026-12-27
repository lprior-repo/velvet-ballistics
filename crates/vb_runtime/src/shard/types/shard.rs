use vb_core::{AggregateReservation, AggregateResourceCapacity, AggregateResourceUsage};

#[derive(Default)]
pub(crate) struct AdmissionLedger {
    pub(crate) active_usage: AggregateResourceUsage,
    pub(crate) aggregate_capacity: Option<AggregateResourceCapacity>,
    pub(crate) reservations: IndexMap<RunId, AggregateReservation>,
    pub(crate) values: crate::shard::value_reservation::ValueReservations,
    pub(crate) pending_quota_reservation: Option<(RunId, PendingQuotaReservation)>,
}

pub struct Shard {
    pub(crate) ledger: AdmissionLedger,
    pub(crate) secret_availability: std::sync::Arc<[Box<str>]>,
    pub(crate) command_queue: ShardCommandQueue,
    pub(super) runs: IndexMap<RunId, RunState>,
    pub(super) run_aggregate: RunAggregate,
    pub(crate) journal_sequences: IndexMap<RunId, EventSeq>,
    /// The attempt of each live run that an operator retried.
    pub(crate) journal_attempts: IndexMap<RunId, NonZeroU16>,
    pub(crate) pending_ask_authorities: IndexMap<RunId, PendingAskAuthority>,
    pub(crate) open_gates: IndexMap<GateId, OpenGate>,
    pub(crate) bound_open_gates: IndexMap<GateId, BoundOpenGate>,
    pub(crate) accounted_executed_steps: IndexMap<RunId, u64>,
    pub(crate) frame_pools: FramePools,
    pub(crate) trace_ring: TraceRing,
    pub(crate) counters: ShardCounters,
    pub(crate) quota: crate::quota::SharedQuotaLedger,
    pub(crate) charged_quotas: IndexMap<RunId, (Option<vb_core::ids::TenantId>, u64)>,
    pub(crate) step_budget_per_tick: u64,
    pub(crate) max_active_runs: usize,
    pub(crate) max_open_gates: usize,
    pub(crate) policy: vb_core::policy::RuntimePolicy,
    pub(crate) artifact_store: crate::admission::SharedAcceptedArtifactStore,
    pub(crate) control: ShardControlState,
    pub(crate) journal: SharedRuntimeJournal,
    pub(crate) fencing_tokens: super::fencing::FencingTokens,
}

pub(crate) struct ShardControlState {
    pub(super) inspect_response: Option<InspectResponse>,
    pub(super) shutting_down: bool,
    pub(crate) drain_unfinished: bool,
    pub(super) current_tick: TimerTick,
    pub(crate) completion_capture: crate::runtime::completion_observation::CompletionCapture,
    pub(super) last_lifetime_expiry: Option<(RunId, u64)>,
    pub(crate) passed: crate::shard::turn::Passed,
    pub(crate) retry_withheld: IndexMap<RunId, crate::shard::RetryWithheld>,
}

impl ShardControlState {
    pub(super) fn new() -> Self {
        Self {
            inspect_response: None,
            shutting_down: false,
            drain_unfinished: false,
            current_tick: TimerTick::new(0),
            completion_capture: crate::runtime::completion_observation::CompletionCapture::default(
            ),
            last_lifetime_expiry: None,
            passed: crate::shard::turn::Passed::default(),
            retry_withheld: IndexMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShardStatus {
    pub health: ShardHealth,
    pub running: bool,
    pub shutting_down: bool,
    pub command_queue_depth: usize,
    pub command_queue_capacity: usize,
    pub active_runs: usize,
    /// Current reservations. Graceful shutdown releases these even if run state remains.
    pub active_usage: AggregateResourceUsage,
    /// Shard-local limits, configured independently of the shared cost ledger.
    pub aggregate_capacity: Option<AggregateResourceCapacity>,
    pub max_active_runs: usize,
    pub trace_capacity: usize,
    pub trace_dropped: u64,
    pub step_budget_per_tick: u64,
    pub runtime_policy: vb_core::policy::RuntimePolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShardHealth {
    Running,
    ShuttingDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShardConfig {
    pub command_queue_capacity: usize,
    pub trace_capacity: usize,
    pub step_budget_per_tick: u64,
    pub max_active_runs: usize,
    pub max_open_gates: usize,
    pub policy: vb_core::policy::RuntimePolicy,
}

#[must_use]
pub const fn is_valid_trace_capacity(capacity: usize) -> bool {
    capacity > 0
}

#[must_use]
pub const fn is_valid_step_budget_per_tick(budget: u64) -> bool {
    budget > 0
}

impl Default for ShardConfig {
    fn default() -> Self {
        Self {
            command_queue_capacity: 1024,
            trace_capacity: 4096,
            step_budget_per_tick: 1000,
            max_active_runs: 1024,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Strict,
        }
    }
}

impl ShardConfig {
    /// Build a shard with aggregate admission limits and the default journal.
    pub fn build_with_aggregate_capacity(
        self,
        capacity: AggregateResourceCapacity,
    ) -> RuntimeResult<Shard> {
        let mut shard = Shard::new(self)?;
        shard.set_aggregate_capacity(capacity)?;
        Ok(shard)
    }
}
