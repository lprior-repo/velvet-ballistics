#![forbid(unsafe_code)]

use core::cmp::Ordering;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Timers stand in the order of their deadlines, and those of one moment in
/// the order of their runs.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (deadline == Ordering::Less || (deadline == Ordering::Equal && other < run)),
))]
pub(super) const fn comes_before(deadline: Ordering, other: u64, run: u64) -> bool {
    match deadline {
        Ordering::Less => true,
        Ordering::Equal => other < run,
        Ordering::Greater => false,
    }
}

/// Where the timer of a run goes: the places that hold it now in both tables,
/// or the first free ones, and the number of timers after that. Nothing when
/// only one table knows the run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (entry, step) {
        (Some(entry), Some(step)) => Some((entry, step, len)),
        (None, None) => if len < usize::MAX { Some((len, len, (len + 1) as usize)) } else { None },
        _ => None,
    }),
))]
// Each index carries its own predicate, tagged true for an existing slot
// and false for the append position. Keep mismatches separate so Flux sees
// which presence bit is false at each return.
#[cfg_attr(flux, flux_rs::sig(fn[hrn e: (int, bool) -> bool, hrn s: (int, bool) -> bool](
    Option<usize{v: e(v, true)}>[@has_entry], Option<usize{v: s(v, true)}>[@has_step], len: usize)
    -> Option<(usize{v: e(v, has_entry) && (has_entry || v == len)},
               usize{v: s(v, has_step) && (has_step || v == len)},
               usize[if has_entry { len } else { len + 1 }])>
        [(has_entry && has_step) || (!has_entry && !has_step && len < usize::MAX)]
    requires e(len, false) && s(len, false)))]
pub(super) const fn places(
    entry: Option<usize>,
    step: Option<usize>,
    len: usize,
) -> Option<(usize, usize, usize)> {
    match (entry, step) {
        (Some(entry), Some(step)) => Some((entry, step, len)),
        (None, None) => match len.checked_add(1) {
            Some(more) => Some((len, len, more)),
            None => None,
        },
        (None, Some(_)) => None,
        (Some(_), None) => None,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out =>
    requires at < old(entries)@.len(),
    ensures out == old(entries)@[at as int],
        final(entries)@ =~= old(entries)@.update(at as int, value),
))]
fn replace_slot<T>(entries: &mut [Option<T>], at: usize, value: Option<T>) -> Option<T> {
    if at >= entries.len() {
        return None;
    }
    let (_, rest) = entries.split_at_mut(at);
    let slot = rest.first_mut()?;
    let previous = slot.take();
    *slot = value;
    previous
}

/// Slide a single vacant slot toward the destination, preserving neighbor order.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (from < old(entries)@.len() && to < old(entries)@.len()),
    final(entries)@ =~= (if out {
        old(entries)@.remove(from as int).insert(to as int, value)
    } else { old(entries)@ }),
))]
fn move_slot<T>(entries: &mut [Option<T>], from: usize, to: usize, value: Option<T>) -> bool {
    if from >= entries.len() || to >= entries.len() {
        return false;
    }
    replace_slot(entries, from, None);
    let mut gap = from;
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(
        invariant
            from < old(entries)@.len(), to < entries@.len(), gap < entries@.len(),
            entries@.len() == old(entries)@.len(),
            entries@ =~= old(entries)@.remove(from as int).insert(gap as int, None),
        decreases if gap < to { to - gap } else { gap - to },
    ))]
    while gap != to {
        let next = if gap < to {
            gap.saturating_add(1)
        } else {
            gap.saturating_sub(1)
        };
        let neighbor = replace_slot(entries, next, None);
        replace_slot(entries, gap, neighbor);
        gap = next;
    }
    replace_slot(entries, to, value);
    true
}

/// Takes what stands at `from` out, puts the entry at `to`, and moves what
/// stands between by one place. Changes nothing when a place does not exist.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (from < old(entries)@.len() && to < old(entries)@.len()),
    final(entries)@ == (if out {
        old(entries)@.remove(from as int).insert(to as int, Some(entry))
    } else {
        old(entries)@
    }),
))]
pub(super) fn put<T>(entries: &mut [Option<T>], from: usize, to: usize, entry: T) -> bool {
    move_slot(entries, from, to, Some(entry))
}

/// Takes the entry at `at` out of the first `len` and closes the gap.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (at < len && len <= old(entries)@.len()),
    final(entries)@ == (if out {
        old(entries)@.remove(at as int).insert(len - 1, None)
    } else {
        old(entries)@
    }),
))]
pub(super) fn take<T>(entries: &mut [Option<T>], at: usize, len: usize) -> bool {
    if at >= len || len > entries.len() {
        return false;
    }
    move_slot(entries, at, len.saturating_sub(1), None)
}

/// Takes the entry at `at` out of the first `len`. The last one takes its
/// place, so this is for a table without an order.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (at < len && len <= old(entries)@.len()),
    final(entries)@ == (if out {
        old(entries)@.update(at as int, old(entries)@[len - 1]).update(len - 1, None)
    } else {
        old(entries)@
    }),
))]
pub(super) fn take_unordered<T>(entries: &mut [Option<T>], at: usize, len: usize) -> bool {
    if at >= len || len > entries.len() {
        return false;
    }
    let last = len.saturating_sub(1);
    let tail = replace_slot(entries, last, None);
    if at != last {
        replace_slot(entries, at, tail);
    }
    true
}

/// Whether a run may set a timer: it replaces its own, or every table has a
/// place left within the capacity.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (has_timer || (used < capacity && used < places)),
))]
#[cfg_attr(flux, flux_rs::sig(fn(has_timer: bool, used: usize, capacity: usize, places: usize) -> bool[has_timer || (used < capacity && used < places)]))]
pub(super) const fn may_set(has_timer: bool, used: usize, capacity: usize, places: usize) -> bool {
    has_timer || (used < capacity && used < places)
}

#[cfg(test)]
#[path = "timer_table_tests.rs"]
mod tests;

#[cfg(all(test, not(kani)))]
#[path = "timer_place_tests.rs"]
mod place_tests;
