#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A row behind the admission of a run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrefixRow {
    Compatibility,
    Tenant,
    Origin,
    Work,
}

/// What the rows so far recorded, and the place of the next one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Prefix {
    pub(super) next_seq: u64,
    pub(super) compatibility: bool,
    pub(super) tenant: bool,
    pub(super) origin: bool,
    pub(super) closed: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (Prefix {
        next_seq: 2, compatibility: false, tenant: false, origin: false, closed: false,
    }),
))]
pub(super) const fn after_admission() -> Prefix {
    Prefix {
        next_seq: 2,
        compatibility: false,
        tenant: false,
        origin: false,
        closed: false,
    }
}

/// The prefix after one more row, or nothing when the row is not allowed there.
/// `seq` is the place of a row of this run. The work of the run closes the prefix.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if row is Work {
        Some(Prefix { closed: true, ..at })
    } else if at.closed || at.origin || seq != Some(at.next_seq) || at.next_seq == u64::MAX {
        None
    } else {
        let next_seq = (at.next_seq + 1) as u64;
        match row {
            PrefixRow::Compatibility if !at.compatibility =>
                Some(Prefix { next_seq, compatibility: true, ..at }),
            PrefixRow::Tenant if !at.tenant => Some(Prefix { next_seq, tenant: true, ..at }),
            PrefixRow::Origin if budgeted => Some(Prefix { next_seq, origin: true, ..at }),
            _ => None,
        }
    }),
))]
pub(super) const fn follow(
    at: Prefix,
    row: PrefixRow,
    seq: Option<u64>,
    budgeted: bool,
) -> Option<Prefix> {
    if matches!(row, PrefixRow::Work) {
        return Some(Prefix { closed: true, ..at });
    }
    let next_seq = match (seq, at.next_seq.checked_add(1)) {
        (Some(seq), Some(next)) if seq == at.next_seq && !at.closed && !at.origin => next,
        _ => return None,
    };
    record_metadata(at, row, next_seq, budgeted)
}

/// Record a prefix field once, after checking the row's place.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match row {
        PrefixRow::Compatibility if !at.compatibility =>
            Some(Prefix { next_seq, compatibility: true, ..at }),
        PrefixRow::Tenant if !at.tenant => Some(Prefix { next_seq, tenant: true, ..at }),
        PrefixRow::Origin if budgeted => Some(Prefix { next_seq, origin: true, ..at }),
        _ => None,
    }),
))]
const fn record_metadata(
    at: Prefix,
    row: PrefixRow,
    next_seq: u64,
    budgeted: bool,
) -> Option<Prefix> {
    match row {
        PrefixRow::Compatibility if !at.compatibility => Some(Prefix {
            next_seq,
            compatibility: true,
            ..at
        }),
        PrefixRow::Tenant if !at.tenant => Some(Prefix {
            next_seq,
            tenant: true,
            ..at
        }),
        PrefixRow::Origin if budgeted => Some(Prefix {
            next_seq,
            origin: true,
            ..at
        }),
        _ => None,
    }
}

/// A run with a budget needs the moment its budget started.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (budgeted ==> at.origin),
))]
pub(super) const fn complete(at: Prefix, budgeted: bool) -> bool {
    at.origin || !budgeted
}
