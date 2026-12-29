#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Decision {
    Summary,
    CountOnly,
    Required,
    UnprovenAttempt,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!terminated && evidence),
))]
pub(super) fn wait_evidence(terminated: bool, evidence: bool) -> bool {
    !terminated && evidence
}

// This gate precedes capture decoding: a missing wait cannot be turned
// into a capture error. A success cut can precede the first scheduled wait.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!waits || success_cut || receipt),
))]
pub(super) fn wait_permits(waits: bool, success_cut: bool, receipt: bool) -> bool {
    !waits || success_cut || receipt
}

// Applied only after scalar capture validation. Timed asks deliberately
// retain the summary fallback even in plans that otherwise need replay.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Required) == (!(repeated && actions) && !timed && first
        && (repeated || actions || waits || success_cut)),
    (out is UnprovenAttempt) == (!(repeated && actions) && !timed && !first
        && (repeated || actions || waits || success_cut)),
    (out is CountOnly) == (!(repeated && actions) && first && (timed || (asks
        && !repeated && !actions && !waits && !success_cut))),
))]
pub(super) fn select_replay(
    repeated: bool,
    actions: bool,
    waits: bool,
    success_cut: bool,
    asks: bool,
    timed: bool,
    first: bool,
) -> Decision {
    if repeated && actions {
        return Decision::Summary;
    }
    let required = repeated || actions || waits || success_cut;
    if timed || !required {
        if (asks || timed) && first {
            Decision::CountOnly
        } else {
            Decision::Summary
        }
    } else if first {
        Decision::Required
    } else {
        Decision::UnprovenAttempt
    }
}
