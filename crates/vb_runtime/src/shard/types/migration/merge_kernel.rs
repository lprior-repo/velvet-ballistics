#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The commands that one run has waiting in a shard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct MigrationRunCounts {
    pub(crate) pending: u32,
    pub(crate) submissions: u32,
    pub(crate) retained_depth: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Merge {
    Merged(MigrationRunCounts),
    /// The counts contradict each other.
    Broken,
    /// More would wait than this limit allows.
    TooDeep(u32),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (a, b) {
        (Some(x), Some(y)) => Some(if x <= y { x } else { y }),
        (Some(x), None) => Some(x),
        (None, _) => b,
    }),
))]
const fn lower(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(x), Some(y)) if x <= y => Some(x),
        (Some(_), Some(y)) => Some(y),
        (Some(x), None) => Some(x),
        (None, _) => b,
    }
}

/// Joins the waiting commands of a run in two shards. The strictest depth that
/// any side holds applies to the sum.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == Merge::Broken <==> (source.pending == 0 || source.submissions > source.pending
        || target.submissions > target.pending
        || (target.pending == 0 && target.retained_depth is Some)),
    out matches Merge::Merged(sum) ==> sum.pending == target.pending + source.pending
        && sum.submissions == target.submissions + source.submissions
        && (target.retained_depth matches Some(limit) ==> sum.pending <= limit)
        && (source.retained_depth matches Some(limit) ==> sum.pending <= limit)
        && (depth matches Some(limit) ==> sum.pending <= limit)
        && (target.retained_depth matches Some(limit) ==> sum.retained_depth matches Some(least) && least <= limit)
        && (source.retained_depth matches Some(limit) ==> sum.retained_depth matches Some(least) && least <= limit)
        && (depth matches Some(limit) ==> sum.retained_depth matches Some(least) && least <= limit)
        && (sum.retained_depth is None ==> target.retained_depth is None
            && source.retained_depth is None && depth is None)
        && (sum.retained_depth matches Some(limit) ==> sum.retained_depth == target.retained_depth
            || sum.retained_depth == source.retained_depth || sum.retained_depth == depth),
    out matches Merge::TooDeep(limit) ==> target.pending + source.pending > limit,
))]
pub(super) const fn merge(
    target: MigrationRunCounts,
    source: MigrationRunCounts,
    depth: Option<u32>,
) -> Merge {
    if source.pending == 0
        || source.submissions > source.pending
        || target.submissions > target.pending
        || (target.pending == 0 && target.retained_depth.is_some())
    {
        return Merge::Broken;
    }
    let retained_depth = lower(lower(target.retained_depth, source.retained_depth), depth);
    let Some(pending) = target.pending.checked_add(source.pending) else {
        return Merge::TooDeep(u32::MAX);
    };
    match retained_depth {
        Some(limit) if pending > limit => return Merge::TooDeep(limit),
        _ => {}
    }
    match target.submissions.checked_add(source.submissions) {
        Some(submissions) => Merge::Merged(MigrationRunCounts {
            pending,
            submissions,
            retained_depth,
        }),
        None => Merge::TooDeep(u32::MAX),
    }
}

/// Whether both queues fit into the target.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (target + source <= capacity),
))]
pub(super) const fn queues_fit(target: usize, source: usize, capacity: usize) -> bool {
    match target.checked_add(source) {
        Some(total) => total <= capacity,
        None => false,
    }
}

#[cfg(test)]
#[path = "merge_boundary_tests.rs"]
mod merge_boundary_tests;
