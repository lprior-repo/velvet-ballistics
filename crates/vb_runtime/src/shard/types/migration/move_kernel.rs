#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// One queue while its commands move: how many it had, how many wait in it now
/// and how many are staged beside it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Side {
    pub(crate) fenced: bool,
    pub(crate) original: usize,
    pub(crate) waiting: usize,
    pub(crate) staged: usize,
}

/// Whether the move may begin: both queues are closed, every command of the
/// source is staged, the target has only its own, and the plan was made for
/// exactly these commands.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (target.fenced && source.fenced && source_staged && planned == Some(source.original)
        && target.waiting == target.original && source.waiting == 0
        && source.staged == source.original),
))]
pub(crate) fn may_begin(
    target: Side,
    source: Side,
    source_staged: bool,
    planned: Option<usize>,
) -> bool {
    target.fenced
        && source.fenced
        && source_staged
        && planned == Some(source.original)
        && target.waiting == target.original
        && source.waiting == 0
        && source.staged == source.original
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Moved {
    All,
    Overflow,
    Lost,
}

/// Whether every command of the source reached the target and none was added.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is All <==> source.staged == 0 && target.waiting == target.original + source.original,
    out is Overflow <==> target.original + source.original > usize::MAX,
))]
pub(crate) const fn moved(target: Side, source: Side) -> Moved {
    match target.original.checked_add(source.original) {
        None => Moved::Overflow,
        Some(total) if source.staged == 0 && target.waiting == total => Moved::All,
        Some(_) => Moved::Lost,
    }
}

/// Whether a queue has all its own commands back and none beside it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (side.staged == 0 && side.waiting == side.original),
))]
pub(crate) const fn is_restored(side: Side) -> bool {
    side.staged == 0 && side.waiting == side.original
}

/// How many commands a failed move gives back to the source, if the target
/// still has at least its own.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if original <= collected { Some((collected - original) as usize) } else { None }),
))]
pub(crate) const fn to_give_back(collected: usize, original: usize) -> Option<usize> {
    collected.checked_sub(original)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Other,
    Itself,
    Missing,
}

/// Which shard the waiting commands of `source` may move to.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Itself <==> target == source,
    out is Other <==> target != source && target < shards,
))]
pub(crate) const fn place_for(source: usize, target: usize, shards: usize) -> Target {
    if target == source {
        Target::Itself
    } else if target < shards {
        Target::Other
    } else {
        Target::Missing
    }
}

/// Whether the commands of a run that will wait in the target respect a depth.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (waiting <= depth)))]
#[cfg_attr(flux, flux_rs::sig(fn(waiting: u32, depth: u32) -> bool[waiting <= depth]))]
pub(crate) const fn holds_depth(waiting: u32, depth: u32) -> bool {
    waiting <= depth
}
