#![forbid(unsafe_code)]

use core::num::NonZeroU16;
use crossbeam_queue::ArrayQueue;
use indexmap::{IndexMap, IndexSet};
use std::time::Instant;
use vb_core::action::{ActionContract, ActionTicket};
use vb_core::capability::CapabilitySet;
use vb_core::frame::{RunFrame, RunFrameCheckpointV1};
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::manual_gate::{
    ApproverId, BoundManualGate, GateDecisionInput, GateId, ManualGate, OperatorTrust,
};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_core::workflow::CompiledWorkflow;
use vb_storage::EventSeq;

use crate::RuntimeResult;
use crate::counters::ShardCounters;
use crate::frame_pool::FramePools;
use crate::journal::SharedRuntimeJournal;
use crate::primitives::collect::{CollectStates, CollectStatesCheckpointV1};

use crate::trace::TraceRing;

include!("types/pending_timer.rs");

include!("types/commands.rs");

include!("types/command_identity.rs");

include!("types/pending_quota.rs");

include!("types/recover.rs");

include!("types/ask.rs");

include!("types/inspect.rs");

include!("types/introspection.rs");

#[path = "types/queue_capacity.rs"]
mod queue_capacity;
include!("types/command_queue.rs");

include!("types/command_queue_quota.rs");

mod aggregate_admission;
include!("types/run_aggregate.rs");

include!("types/run_aggregate_terminal.rs");
include!("types/timer_generations.rs");

include!("types/shard.rs");

include!("types/runtime_state.rs");
include!("types/resume.rs");

include!("types/timers.rs");

include!("types/tests.rs");

#[cfg(test)]
#[path = "types/terminal_membership_tests.rs"]
mod terminal_membership_tests;

include!("types/format_snapshot_tests.rs");

#[cfg(test)]
#[path = "types/queue_custody_tests.rs"]
mod queue_custody_tests;

#[path = "types/migration/custody_stage.rs"]
mod custody_stage;
include!("types/command_queue_migration.rs");

#[path = "types/migration/index_plan.rs"]
mod index_plan;
pub(crate) use index_plan::move_kernel;
#[path = "types/migration/rollback_state.rs"]
mod rollback_state;

#[cfg(test)]
#[path = "types/migration/queue_migration_tests.rs"]
mod queue_migration_tests;
