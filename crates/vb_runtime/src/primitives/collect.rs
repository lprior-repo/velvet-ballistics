#![forbid(unsafe_code)]

#[cfg(kani)]
use std::collections::BTreeMap as Map;
#[cfg(not(kani))]
use std::collections::HashMap as Map;
#[cfg(any(test, kani, feature = "test-util"))]
use vb_core::time::DeterministicTimeSource;
use vb_core::time::{RealTimeSource, TimeError, TimeSource};

use serde::{Deserialize, Serialize};
use vb_core::errors::{
    CollectExtraHydrationFailureKind, CollectPageOrderViolationKind, EngineError,
};
use vb_core::frame::RunFrame;
use vb_core::ids::{EventSeq, ListId, RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;
use vb_storage::JournalEvent;

use super::helpers::{
    expect_list, jump_to, jump_to_body, jump_to_next, preflight_slot_writes, require_next_step,
    require_output,
};

mod checkpoint;
mod checkpoint_restore;
#[path = "collect/page_identity.rs"]
mod page_identity;
#[path = "collect/page_kernel.rs"]
mod page_kernel;
#[path = "collect/transport_guard.rs"]
mod transport_guard;
pub use checkpoint::{CollectStatesCheckpointV1, CollectStatesCheckpointV1Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectPaginationState {
    pub run_id: RunId,
    pub collector_slot: SlotIdx,
    pub source: ListId,
    pub current_page: ListId,
    pub cursor: usize,
    pub page_size: usize,
    pub item_count: usize,
    pub limit: usize,
    pub time_limit_ms: Option<u64>,
    pub start_millis: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectFrameExtra {
    Pagination(CollectPaginationState),
    Finalization {
        run_id: RunId,
        collector_slot: SlotIdx,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CollectStates {
    entries: Map<(RunId, SlotIdx), CollectPaginationState>,
    lineages: Map<(RunId, SlotIdx), CollectPageLineage>,
    total_items_consumed: u64,
    total_pages_delivered: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct CollectPageLineage {
    previous_page: Option<ListId>,
    stale_pages: Vec<ListId>,
}

include!("collect/states.rs");

include!("collect/finalization.rs");

include!("collect/hydration.rs");

include!("collect/execute.rs");

include!("collect/helpers.rs");

include!("collect/kani.rs");

#[cfg(test)]
#[path = "collect/tests.rs"]
mod tests;
