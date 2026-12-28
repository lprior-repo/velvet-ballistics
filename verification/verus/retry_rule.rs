#[path = "../../crates/vb_runtime/src/shard/helpers/retry_rule.rs"]
mod retry_rule;

use retry_rule::{Rule, Start};
use vstd::prelude::*;

verus! {

/// The failures of a run, each with whether it is tried again, its delay and
/// whether its step has a rule of its own. `drive_retry` and `retry_timer` stand
/// for the two places in production that start an attempt. Each retry is started
/// by one of them or left to the retry check, and none is started twice.
fn start_retries(failures: &[(bool, u64, bool)]) -> (out: (u64, u64, u64))
    requires failures@.len() < u64::MAX,
    ensures out.0 + out.1 + out.2 <= failures@.len(),
        (forall|i: int| 0 <= i < failures@.len() ==> (#[trigger] failures@[i]).0)
            ==> out.0 + out.1 + out.2 == failures@.len(),
{
    let mut now: u64 = 0;
    let mut waiting: u64 = 0;
    let mut checked: u64 = 0;
    let mut i: usize = 0;
    while i < failures.len()
        invariant
            i <= failures@.len() < u64::MAX, now + waiting + checked <= i,
            (forall|k: int| 0 <= k < i ==> (#[trigger] failures@[k]).0) ==> now + waiting + checked == i,
        decreases failures@.len() - i,
    {
        let (again, delay_ms, own) = failures[i];
        let drive_retry = matches!(retry_rule::start(again, delay_ms, own), Start::Now);
        let retry_timer = matches!(retry_rule::start(again, delay_ms, own), Start::AfterWait);
        assert(!(drive_retry && retry_timer));
        if drive_retry { now += 1; }
        if retry_timer { waiting += 1; }
        if matches!(retry_rule::start(again, delay_ms, own), Start::ByCheck) { checked += 1; }
        i += 1;
    }
    (now, waiting, checked)
}

/// A ticket that is scheduled again and again, each time with the limit that
/// its rule names then. It never allows fewer attempts than it did.
fn schedule(limits: &[u16], capacity: u16) -> (out: u16)
    ensures out >= capacity, forall|i: int| 0 <= i < limits@.len() ==> out >= #[trigger] limits@[i],
{
    let mut now = capacity;
    let mut i: usize = 0;
    while i < limits.len()
        invariant
            i <= limits@.len(), now >= capacity,
            forall|k: int| 0 <= k < i ==> now >= #[trigger] limits@[k],
        decreases limits@.len() - i,
    {
        now = retry_rule::raised(now, limits[i]);
        i += 1;
    }
    now
}

/// A failure is offered a retry only where a limit can be read, so no action
/// is tried again without a bound.
fn a_retry_has_a_limit(own: bool, followed_by_check: bool) -> (out: bool)
    ensures out ==> own || followed_by_check,
{
    retry_rule::allows_retry(retry_rule::rule_of(own, followed_by_check))
}

}
