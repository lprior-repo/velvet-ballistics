const CALLS: [&str; 2] = ["checkpoint_due::due", "checkpoint_due::end"];

#[path = "crates/vb_runtime/src/shard/checkpoint_due.rs"]
mod checkpoint_due;

fn eligible(rows: u64, last: u64, every: u64, paused: bool) -> bool {
    checkpoint_due::due(rows, last, every, paused)
}

fn slice(next: u64, synced: u64) -> u64 {
    checkpoint_due::end(next, synced)
}
