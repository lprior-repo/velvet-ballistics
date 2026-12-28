#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Where the limit on the attempts of a step comes from.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    /// The step names it.
    Own,
    /// The retry check after the step reads it from a slot.
    Check,
    Missing,
}

/// The rule of a step. Its own rule comes first.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Own <==> own,
    out is Missing <==> !own && !followed_by_check,
))]
pub(crate) const fn rule_of(own: bool, followed_by_check: bool) -> Rule {
    if own {
        Rule::Own
    } else if followed_by_check {
        Rule::Check
    } else {
        Rule::Missing
    }
}

/// Whether a failure of the step may be tried again at all.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == !(rule is Missing)))]
pub(crate) const fn allows_retry(rule: Rule) -> bool {
    !matches!(rule, Rule::Missing)
}

/// How the next attempt of a failed action starts.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    /// In the same commit as the failure.
    Now,
    /// When its timer fires.
    AfterWait,
    /// When the run is driven through its retry check.
    ByCheck,
    /// The failure is not retried.
    Never,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Never <==> !again,
    out is AfterWait <==> again && delay_ms > 0,
    out is Now <==> again && delay_ms == 0 && own_rule,
))]
pub(crate) const fn start(again: bool, delay_ms: u64, own_rule: bool) -> Start {
    if !again {
        Start::Never
    } else if delay_ms > 0 {
        Start::AfterWait
    } else if own_rule {
        Start::Now
    } else {
        Start::ByCheck
    }
}

/// The attempts that a ticket allows once the rule of its step is known.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out >= capacity, out >= limit, out == capacity || out == limit,
))]
pub(crate) const fn raised(capacity: u16, limit: u16) -> u16 {
    if limit > capacity { limit } else { capacity }
}

/// Whether a run with this limit on its timers may wait for a retry.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (max_timers != Some(0u32))))]
pub(crate) const fn may_wait(max_timers: Option<u32>) -> bool {
    !matches!(max_timers, Some(0))
}
