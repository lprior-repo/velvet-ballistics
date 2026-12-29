#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The rows that a run has before it is first driven.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Accepted,
    Admitted { budgeted: bool },
    Compatibility,
    Tenant,
    Origin,
    Other,
}

/// How far the rows have been read, and which of them were seen.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Seen {
    pub(super) next: u64,
    pub(super) budgeted: bool,
    pub(super) compatibility: bool,
    pub(super) tenant: bool,
    pub(super) origin: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Goes(Seen),
    /// Another kind of row stands here: the run was already driven, or never began.
    NotPristine,
    /// The row is of another run or out of its place.
    Mismatch,
    Overflow,
}

/// Whether a row kind may stand where the reader is.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match row {
        Row::Accepted => seen.next == 0,
        Row::Admitted { .. } => seen.next == 1,
        Row::Compatibility => seen.next > 1 && !seen.origin && !seen.compatibility,
        Row::Tenant => seen.next > 1 && !seen.origin && !seen.tenant,
        Row::Origin => seen.next > 1 && seen.budgeted && !seen.origin,
        Row::Other => false,
    }),
))]
const fn may_stand(seen: Seen, row: Row) -> bool {
    match row {
        Row::Accepted => seen.next == 0,
        Row::Admitted { .. } => seen.next == 1,
        Row::Compatibility => seen.next > 1 && !seen.origin && !seen.compatibility,
        Row::Tenant => seen.next > 1 && !seen.origin && !seen.tenant,
        Row::Origin => seen.next > 1 && seen.budgeted && !seen.origin,
        Row::Other => false,
    }
}

/// Reads one more row. It goes on only with a row of this run, at the next
/// place, of a kind that may stand there and was not read before.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out matches Step::Goes(after) ==> same_run && seq == seen.next && after.next == seen.next + 1
        && (match row {
            Row::Accepted => seen.next == 0 && after == (Seen { next: after.next, ..seen }),
            Row::Admitted { budgeted } => seen.next == 1
                && after == (Seen { next: after.next, budgeted, ..seen }),
            Row::Compatibility => seen.next > 1 && !seen.compatibility && !seen.origin
                && after == (Seen { next: after.next, compatibility: true, ..seen }),
            Row::Tenant => seen.next > 1 && !seen.tenant && !seen.origin
                && after == (Seen { next: after.next, tenant: true, ..seen }),
            Row::Origin => seen.next > 1 && !seen.origin && seen.budgeted
                && after == (Seen { next: after.next, origin: true, ..seen }),
            Row::Other => false,
        }),
    out is NotPristine <==> (seen.next == 0 && !(row is Accepted))
        || (seen.next == 1 && !(row is Admitted)),
))]
pub(super) const fn read(seen: Seen, row: Row, same_run: bool, seq: u64) -> Step {
    match (seen.next, row) {
        (0, Row::Accepted) | (1, Row::Admitted { .. }) => {}
        (0 | 1, _) => return Step::NotPristine,
        _ => {}
    }
    if !same_run || seq != seen.next || !may_stand(seen, row) {
        return Step::Mismatch;
    }
    let Some(next) = seen.next.checked_add(1) else {
        return Step::Overflow;
    };
    Step::Goes(record(Seen { next, ..seen }, row))
}

/// Record only the flag carried by this row, retaining the advanced sequence.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match row {
        Row::Admitted { budgeted } => Seen { budgeted, ..seen },
        Row::Compatibility => Seen { compatibility: true, ..seen },
        Row::Tenant => Seen { tenant: true, ..seen },
        Row::Origin => Seen { origin: true, ..seen },
        Row::Accepted | Row::Other => seen,
    }),
))]
const fn record(seen: Seen, row: Row) -> Seen {
    match row {
        Row::Admitted { budgeted } => Seen { budgeted, ..seen },
        Row::Compatibility => Seen {
            compatibility: true,
            ..seen
        },
        Row::Tenant => Seen {
            tenant: true,
            ..seen
        },
        Row::Origin => Seen {
            origin: true,
            ..seen
        },
        Row::Accepted | Row::Other => seen,
    }
}

/// The reader before the first row.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (Seen { next: 0, budgeted: false, compatibility: false, tenant: false, origin: false }),
))]
pub(super) const fn start() -> Seen {
    Seen {
        next: 0,
        budgeted: false,
        compatibility: false,
        tenant: false,
        origin: false,
    }
}

/// Whether the rows end with everything that the first drive needs: a run with
/// a budget has the time that its budget counts from.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (seen.budgeted ==> seen.origin),
))]
pub(super) const fn has_origin(seen: Seen) -> bool {
    !seen.budgeted || seen.origin
}
