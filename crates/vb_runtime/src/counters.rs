#![forbid(unsafe_code)]

use core::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
pub struct ShardCounters {
    runs_submitted: AtomicU64,
    runs_completed: AtomicU64,
    runs_failed: AtomicU64,
    steps_executed: AtomicU64,
}

impl Default for ShardCounters {
    fn default() -> Self {
        Self::new()
    }
}

impl ShardCounters {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            runs_submitted: AtomicU64::new(0),
            runs_completed: AtomicU64::new(0),
            runs_failed: AtomicU64::new(0),
            steps_executed: AtomicU64::new(0),
        }
    }

    pub fn inc_submitted(&self) {
        Self::saturating_add_atomic(&self.runs_submitted, 1);
    }

    pub fn inc_completed(&self) {
        Self::saturating_add_atomic(&self.runs_completed, 1);
    }

    pub fn inc_failed(&self) {
        Self::saturating_add_atomic(&self.runs_failed, 1);
    }

    pub fn add_steps(&self, count: u64) {
        Self::saturating_add_atomic(&self.steps_executed, count);
    }

    fn saturating_add_atomic(counter: &AtomicU64, delta: u64) {
        let mut current = counter.load(Ordering::Relaxed);
        loop {
            let next = current.saturating_add(delta);
            if current == next {
                return;
            }
            match counter.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed)
            {
                Ok(_) => return,
                Err(actual) => current = actual,
            }
        }
    }
}

#[cfg(test)]
#[path = "counters/tests.rs"]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterSnapshot {
    pub runs_submitted: u64,
    pub runs_completed: u64,
    pub runs_failed: u64,
    pub steps_executed: u64,
}

impl ShardCounters {
    pub fn snapshot(&self) -> CounterSnapshot {
        CounterSnapshot {
            runs_submitted: self.runs_submitted.load(Ordering::Relaxed),
            runs_completed: self.runs_completed.load(Ordering::Relaxed),
            runs_failed: self.runs_failed.load(Ordering::Relaxed),
            steps_executed: self.steps_executed.load(Ordering::Relaxed),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ShardMetricsSnapshot {
    pub shard_id: u32,
    pub active_runs: u32,
    pub command_queue_depth: u32,
    pub command_queue_remaining: u32,
    pub pending_timers: u32,
    pub frame_pool_free: u32,
    pub frame_pool_total: u32,
    pub trace_ring_fill_pct: f32,
    pub counters: CounterSnapshot,
}

#[derive(Debug, Clone)]
pub struct RuntimeMetricsSnapshot {
    pub shards: Vec<ShardMetricsSnapshot>,
    pub runs_active: u32,
    pub runs_waiting: u32,
    pub runs_failed_total: u64,
    pub runs_finished_total: u64,
    pub steps_total: u64,
}
