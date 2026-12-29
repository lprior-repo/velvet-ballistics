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
        _ => None,
    }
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
    let (first, last) = if from < to { (from, to) } else { (to, from) };
    if last >= entries.len() {
        return false;
    }
    let Some(moved) = entries.get_mut(first..last.saturating_add(1)) else {
        return false;
    };
    let place = if from < to {
        moved.rotate_left(1);
        moved.last_mut()
    } else {
        moved.rotate_right(1);
        moved.first_mut()
    };
    if let Some(place) = place {
        *place = Some(entry);
    }
    true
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
    if at >= len {
        return false;
    }
    let Some(moved) = entries.get_mut(at..len) else {
        return false;
    };
    moved.rotate_left(1);
    if let Some(slot) = moved.last_mut() {
        *slot = None;
    }
    true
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
    if at >= len {
        return false;
    }
    let Some(moved) = entries.get_mut(at..len) else {
        return false;
    };
    moved.swap(0, len.saturating_sub(at).saturating_sub(1));
    if let Some(slot) = moved.last_mut() {
        *slot = None;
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
