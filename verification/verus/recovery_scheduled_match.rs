#[path = "../../crates/vb_storage/src/recovery/types/replay/recovery_scheduled_match.rs"]
mod recovery_scheduled_match;

use vstd::prelude::*;

verus! {
// For the same projected schedule, compare both checks. The three equality observations are inputs,
// not a proof of HashMap lookup, ActionTicket equality, or digest computation.
fn replay_checks(held: Option<u16>, attempt: u16, ticket: bool, slot: bool, abi: bool)
    -> (out: (Option<bool>, bool))
    ensures
        (out.0 is None) == (held is None),
        (out.0 == Some(true)) == (held is Some && ticket && slot && abi),
        (out.0 == Some(false)) == (held is Some && (!ticket || !slot || !abi)),
        !out.1 == (held is Some && held->Some_0 != attempt),
{
    let fields = match held { None => None, Some(_) => Some((ticket, slot, abi)) };
    (recovery_scheduled_match::completion(fields), recovery_scheduled_match::failure(held, attempt))
}
}
