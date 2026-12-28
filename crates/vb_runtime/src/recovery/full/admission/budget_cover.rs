#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The limits of one budget: its run time, and every other limit in one order
/// that both sides of a comparison share.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Limits {
    pub(super) run_time: u64,
    pub(super) counted: [u64; 27],
}

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Refusal {
    RunTime,
    Insufficient,
}

/// Every counted limit that is needed is at most the recorded one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (forall|i: int| 0 <= i < 27 ==> needed.counted[i] <= recorded.counted[i]),
))]
pub(super) fn covers(recorded: &Limits, needed: &Limits) -> bool {
    let mut at = 0;
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(
        invariant
            at <= 27,
            forall|i: int| 0 <= i < at ==> needed.counted[i] <= recorded.counted[i],
        decreases 27 - at,
    ))]
    while at < 27 {
        match (needed.counted.get(at), recorded.counted.get(at)) {
            (Some(needed), Some(recorded)) if *needed <= *recorded => {}
            _ => return false,
        }
        at = at.saturating_add(1);
    }
    true
}

/// A recovered run goes on only under a recorded budget that covers what its
/// plan needs. The recorded run time is a cap of its own: it may be shorter
/// than the plan's, never longer and never zero.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if recorded.run_time == 0 || recorded.run_time > needed.run_time {
        Err(Refusal::RunTime)
    } else if exists|i: int| 0 <= i < 27 && needed.counted[i] > recorded.counted[i] {
        Err(Refusal::Insufficient)
    } else {
        Ok(())
    }),
))]
pub(super) fn judge(recorded: &Limits, needed: &Limits) -> Result<(), Refusal> {
    if recorded.run_time == 0 || recorded.run_time > needed.run_time {
        Err(Refusal::RunTime)
    } else if covers(recorded, needed) {
        Ok(())
    } else {
        Err(Refusal::Insufficient)
    }
}
