#[path = "../../crates/vb_http/src/limit_policy.rs"]
mod limit_policy;

use vstd::prelude::*;
verus! {

/// An arbitrary configuration vector passes exactly when every dimension
/// is nonempty and each fits its own cap, not merely their aggregate.
fn configuration(settings: &[(usize, usize)], deadline: u128) -> (ok: bool)
    ensures ok == (1 <= deadline <= 60000000000 && forall|j: int| 0 <= j < settings.len() ==>
        1 <= #[trigger] settings@[j].0 <= settings@[j].1),
{
    if !limit_policy::deadline(deadline) { return false; }
    let mut i = 0usize;
    while i < settings.len()
        invariant
            i <= settings.len(),
            forall|j: int| 0 <= j < i ==> 1 <= #[trigger] settings@[j].0 <= settings@[j].1,
        decreases settings.len() - i,
    {
        let (value, cap) = settings[i];
        if !limit_policy::bounded(value, cap) {
            assert(!(1 <= settings@[i as int].0 <= settings@[i as int].1));
            return false;
        }
        i += 1;
    }
    true
}

/// No subsequent read of a monotone clock revives an expired observation.
/// For an accepted configuration success is bounded by one minute.
fn expiry(first: u128, later: u128, budget: u128) -> (ok: (bool, bool))
    requires first <= later,
    ensures !ok.0 ==> !ok.1, ok.1 ==> later <= 60000000000,
{
    let valid = limit_policy::deadline(budget);
    (valid && limit_policy::on_time(first, budget), valid && limit_policy::on_time(later, budget))
}

/// After aggregate validation every individual field fits the same cap.
/// No wrapping sum can authorize a copy, even with arbitrary field lengths.
fn capture(lengths: &[usize], cap: usize) -> (fits: bool)
    ensures fits ==> forall|j: int| 0 <= j < lengths.len() ==> #[trigger] lengths@[j] <= cap,
{
    let mut total = 0usize;
    let mut i = 0usize;
    while i < lengths.len()
        invariant
            i <= lengths.len(), total <= cap,
            forall|j: int| 0 <= j < i ==> #[trigger] lengths@[j] <= total,
        decreases lengths.len() - i,
    {
        match total.checked_add(lengths[i]) {
            Some(next) => total = next,
            None => return false,
        }
        if !limit_policy::fits(total, cap) { return false; }
        i += 1;
    }
    true
}
}
