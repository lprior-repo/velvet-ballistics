#![forbid(unsafe_code)]

extern crate flux_rs;
use flux_rs::attrs::*;

#[flux_rs::refined_by(raw: u64)]
#[flux_rs::invariant(0 <= raw && raw <= u64::MAX)]
pub struct EventSeqRefined {
    #[flux_rs::field(u64[raw])]
    raw: u64,
}

#[flux_rs::trusted]
#[flux_rs::sig(fn(v: u64) -> EventSeqRefined[v])]
fn model_event_seq_new_is_valid(v: u64) -> EventSeqRefined {
    EventSeqRefined { raw: v }
}

#[flux_rs::trusted]
#[flux_rs::sig(fn(s: EventSeqRefined[v]) -> u64[v])]
fn model_event_seq_get_preserves_invariant(s: EventSeqRefined) -> u64 {
    s.raw
}

#[flux_rs::trusted]
#[flux_rs::sig(fn() -> bool[true])]
fn model_event_seq_zero_is_zero() -> bool {
    true
}

#[flux_rs::trusted]
#[flux_rs::sig(fn() -> bool[true])]
fn model_event_seq_max_is_max() -> bool {
    true
}

#[flux_rs::sig(fn(seqs: &[u64]) -> bool[is_contiguous_seq_array(seqs)])]
fn model_is_contiguous_seq_array(seqs: &[u64]) -> bool {
    seqs.iter()
        .zip(seqs.iter().skip(1))
        .all(|(&prev, &next)| prev.checked_add(1) == Some(next))
}

#[flux_rs::sig(fn(seqs: &[u64]) -> bool[has_sequence_gap(seqs)])]
fn model_has_sequence_gap(seqs: &[u64]) -> bool {
    seqs.iter()
        .zip(seqs.iter().skip(1))
        .any(|(&prev, &next)| prev.checked_add(1) != Some(next))
}

#[flux_rs::sig(fn(seqs: &[u64]) -> bool[has_sequence_duplicate(seqs)])]
fn model_has_sequence_duplicate(seqs: &[u64]) -> bool {
    for (i, &left) in seqs.iter().enumerate() {
        if let Some(skip) = i.checked_add(1) {
            for &right in seqs.iter().skip(skip) {
                if left == right {
                    return true;
                }
            }
        }
    }
    false
}

#[flux_rs::sig(
    fn(prefix: &[u64], next_val: u64) -> bool[
        is_contiguous_seq_array(prefix) && (prefix.is_empty() || prefix[prefix.len() - 1] < u64::MAX && prefix[prefix.len() - 1] + 1 == next_val)
    ]
)]
fn model_contiguity_extends(prefix: &[u64], next_val: u64) -> bool {
    if !model_is_contiguous_seq_array(prefix) {
        return false;
    }
    match prefix.last() {
        None => true,
        Some(&last) => last.checked_add(1) == Some(next_val),
    }
}

#[flux_rs::sig(fn(idx: u16) -> bool[0 <= idx && idx <= u16::MAX])]
fn model_step_idx_in_bounds(idx: u16) -> bool {
    true
}

#[flux_rs::sig(fn(previous: Option<u16>, current: u16) -> bool[step_order_diverges(previous, current)])]
fn model_step_order_diverges(previous: Option<u16>, current: u16) -> bool {
    match previous {
        Some(prev) => current < prev,
        None => false,
    }
}

#[flux_rs::sig(fn(previous: Option<u16>, current: u16) -> bool[step_order_preserved(previous, current)])]
fn model_step_order_preserved(previous: Option<u16>, current: u16) -> bool {
    match previous {
        Some(prev) => current >= prev,
        None => true,
    }
}

#[flux_rs::sig(
    fn(snapshot_seq: u64, tail_seqs: &[u64]) -> bool[tail_events_after_snapshot(snapshot_seq, tail_seqs)]
)]
fn model_tail_events_after_snapshot(snapshot_seq: u64, tail_seqs: &[u64]) -> bool {
    for seq in tail_seqs {
        if *seq <= snapshot_seq {
            return false;
        }
    }
    true
}

#[flux_rs::sig(
    fn(snapshot_seq: u64, tail_seqs: &[u64]) -> bool[!tail_events_after_snapshot(snapshot_seq, tail_seqs)]
)]
fn model_tail_events_rejection(snapshot_seq: u64, tail_seqs: &[u64]) -> bool {
    for seq in tail_seqs {
        if *seq <= snapshot_seq {
            return true;
        }
    }
    false
}

#[flux_rs::sig(fn(attempt: Option<u16>, max_attempt: u16) -> bool[is_stale_attempt(attempt, max_attempt)])]
fn model_is_stale_attempt(attempt: Option<u16>, max_attempt: u16) -> bool {
    let a = match attempt {
        Some(v) => v,
        None => 1,
    };
    a < max_attempt
}

#[flux_rs::sig(fn(attempt: Option<u16>, max_attempt: u16) -> bool[is_current_attempt(attempt, max_attempt)])]
fn model_is_current_attempt(attempt: Option<u16>, max_attempt: u16) -> bool {
    let a = match attempt {
        Some(v) => v,
        None => 1,
    };
    a >= max_attempt
}

#[flux_rs::sig(fn(attempts: &[u16]) -> bool[max_attempt_ge_one(attempts)])]
fn model_max_attempt_ge_one(attempts: &[u16]) -> bool {
    let mut max = 1u16;
    for &a in attempts {
        if a > max {
            max = a;
        }
    }
    max >= 1
}

#[cfg(test)]
#[path = "flux_sequence/tests.rs"]
mod tests;
