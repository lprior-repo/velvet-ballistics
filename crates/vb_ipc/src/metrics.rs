#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuntimeMetrics {
    pub shards: Vec<ShardMetrics>,
    pub journal: JournalMetrics,
    pub ipc: IpcMetrics,
    pub totals: AggregateMetrics,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShardMetrics {
    pub shard_id: u32,
    pub active_runs: u32,
    pub ready_queue_depth: u32,
    pub action_queue_depth: u32,
    pub timer_count: u32,
    pub frame_pool_free: u32,
    pub frame_pool_total: u32,
    pub trace_ring_fill_pct: f32,
    pub steps_total: u64,
    pub actions_total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalMetrics {
    pub writer_queue_depth: u32,
    pub total_events: u64,
    pub total_runs: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcMetrics {
    pub connected_clients: u32,
    pub commands_processed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AggregateMetrics {
    pub runs_active: u32,
    pub runs_waiting: u32,
    pub runs_failed_total: u64,
    pub runs_finished_total: u64,
}

#[cfg(test)]
#[path = "metrics/tests.rs"]
mod tests;
