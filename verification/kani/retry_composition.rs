#![forbid(unsafe_code)]
//! Cross-crate properties. Compile the real decision modules with standalone Kani.

#[path = "../../crates/vb_runtime/src/action/dispatch_guard.rs"]
mod dispatch;
#[path = "../../crates/vb_core/src/action/retry.rs"]
mod retry;
#[path = "../../crates/vb_runtime/src/shard/ticket_kernel.rs"]
mod shard;
#[path = "../../crates/vb_storage/src/ticket_guard.rs"]
mod storage;

#[kani::proof]
fn retry_successor_survives_journal_and_dispatch() {
    let (recorded, ticket, capacity, run): (u16, u16, u16, u16) = kani::any();
    let current = shard::recorded_attempt(recorded, ticket);
    let next = retry::next_attempt(recorded, ticket, capacity);
    let eligible = shard::in_bounds(ticket, capacity) && dispatch::another(current, capacity);
    assert_eq!(next.is_some(), eligible, "dispatch and retry disagree");
    if let Some(next) = next {
        assert!(next > recorded && next > ticket, "retry failed to advance");
        assert!(
            storage::successor(current, next, capacity, u16::MAX),
            "journal rejected successor"
        );
        assert_eq!(
            storage::in_capacity(run, next, capacity),
            run != 0,
            "invalid run authority"
        );
        assert_eq!(
            shard::scheduled_attempt(current, next, capacity),
            (next, true)
        );
        kani::cover!(
            recorded > ticket && next == capacity,
            "recorded wins at capacity"
        );
        kani::cover!(
            recorded < ticket && next == u16::MAX,
            "ticket wins at maximum"
        );
    }
    kani::cover!(
        ticket == 0 && recorded < capacity && next.is_none(),
        "zero refused"
    );
}

#[kani::proof]
fn redrive_invalidates_even_matching_attempt_one() {
    use shard::AttemptVerdict::{Current, OutOfBounds, StaleRun};
    let (old, new, limit): (u16, u16, u16) = kani::any();
    let (attempt, fits) = shard::scheduled_attempt(0, 0, limit);
    assert_eq!(attempt, 1);
    assert_eq!(fits, limit != 0);
    let verdict = shard::judge_attempt(old, new, 1, limit, attempt);
    let expected = if old != new {
        StaleRun
    } else if fits {
        Current
    } else {
        OutOfBounds
    };
    assert_eq!(verdict, expected, "run identity before action attempt");
    kani::cover!(old > 0 && old < new && fits, "stale first delivery");
    kani::cover!(old == new && old > 0 && fits, "new delivery");
    kani::cover!(old != new && !fits, "stale before capacity");
}
