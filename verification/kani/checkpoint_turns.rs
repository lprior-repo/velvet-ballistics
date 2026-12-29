#![forbid(unsafe_code)]
//! Standalone proofs over the shipped clock and worker progress kernels.
//! The composition models sampled pauses and write results, not storage I/O.

#[path = "../../crates/vb_runtime/src/shard/checkpoint_due.rs"]
mod checkpoint_due;
mod shard {
    pub(crate) use crate::checkpoint_due;
}
mod progress {
    include!("../../crates/vb_runtime/src/runtime/checkpoint_worker/progress.rs");

    // Observe each watermark individually: oversized must never imply published.
    pub(super) fn marks(p: Progress) -> (u64, u64, u64) {
        (p.saved, p.too_large, p.attempted)
    }
}
use checkpoint_due::{due, end};
use progress::{Progress, marks};

fn elapsed(rows: u64, base: u64, every: u64) -> bool {
    every != 0 && u128::from(rows) >= u128::from(base) + u128::from(every)
}

#[kani::proof]
fn checkpoint_pause_gate() {
    let (rows, last, every, paused): (u64, u64, u64, bool) = kani::any();
    let write = due(rows, last, every, paused);
    assert!(
        write == (paused && elapsed(rows, last, every)),
        "pause interval"
    );
    kani::cover!(write && rows == u64::MAX && every == 1, "last row");
    kani::cover!(!write && rows < last && paused && every > 0, "rollback");
    kani::cover!(!write && every == 0 && paused, "disabled");
}

#[kani::proof]
fn checkpoint_three_slices() {
    let (cursor, target): (u64, u64) = kani::any();
    let a = end(cursor, target);
    let b = end(a, target);
    let c = end(b, target);
    let stop = u128::from(target);
    let start = u128::from(cursor);
    assert!(u128::from(a) == stop.min(start + 256), "durable fence");
    assert!(u128::from(b) == stop.min(start + 512), "second turn");
    assert!(u128::from(c) == stop.min(start + 768), "third turn");
    kani::cover!(
        a < b && b < c && c == u64::MAX,
        "three slices to exhaustion"
    );
    kani::cover!(target < cursor && a == c, "regressed fence");
    kani::cover!(c < target, "more work");
}

#[kani::proof]
fn checkpoint_worker_watermarks() {
    let (saved, large, attempted, update, rows, every): (u64, u64, u64, u64, u64, u64) =
        kani::any();
    let mut p = Progress::default();
    p.published(saved);
    p.oversized(large);
    p.started(attempted);
    p.published(update);
    p.oversized(update);
    p.started(update);
    let (s, l, a) = (saved.max(update), large.max(update), attempted.max(update));
    assert!(marks(p) == (s, l, a), "independent watermarks");
    assert!(p.interval_base() == s.max(l), "interval high water");
    let ready = rows > a && elapsed(rows, s, every) && elapsed(rows, l, every);
    assert!(p.ready(rows, every) == ready, "attempt suppression");
    kani::cover!(s > l && ready, "publication dominates");
    kani::cover!(l > s && ready, "oversize dominates");
    kani::cover!(
        rows == a && elapsed(rows, s.max(l), every),
        "already attempted"
    );
}

#[kani::proof]
fn checkpoint_next_save() {
    let (target, every, next): (u64, u64, u64) = kani::any();
    let (early, late, stored, oversized): (bool, bool, bool, bool) = kani::any();
    let mut p = Progress::default();
    let first = end(0, target);
    let second = end(first, target);
    // Two replay turns, then a possible write. Later pauses replace earlier
    // ones, but a missing pause cannot erase the last eligible image.
    let started = p.ready(target, every);
    if started {
        p.started(target);
    }
    let mut cut = 0;
    if first != 0 && due(first, p.interval_base(), every, early) {
        cut = first;
    }
    if second > first && due(second, p.interval_base(), every, late) {
        cut = second;
    }
    let finish = started && second == target && cut != 0;
    if finish && stored {
        p.published(cut);
    } else if finish && oversized {
        p.oversized(target);
    }

    let eligible = target > 0 && every > 0 && target >= every;
    let expected = if target > 512 || !eligible {
        0
    } else if target > 256 && late {
        target
    } else if early && every <= 256 {
        target.min(256)
    } else {
        0
    };
    let saved = if stored { expected } else { 0 };
    let large = if !stored && oversized && expected != 0 {
        target
    } else {
        0
    };
    let attempted = if eligible { target } else { 0 };
    assert!(marks(p) == (saved, large, attempted), "save disposition");
    // A still-running job does not schedule another prefix yet.
    if target <= 512 {
        let ready = next > attempted && elapsed(next, saved.max(large), every);
        assert!(p.ready(next, every) == ready, "next save eligibility");
    }
    kani::cover!(
        saved == 256 && target == 512 && p.ready(next, every),
        "earlier cut retained"
    );
    kani::cover!(
        large == 512 && !p.ready(next, every) && next > target,
        "oversize backoff"
    );
    kani::cover!(
        finish && !stored && !oversized && next == target + 1 && p.ready(next, every),
        "failed write retry"
    );
}
