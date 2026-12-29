#[path = "../../crates/vb_runtime/src/recovery/full/action_failure_routing/recovery_handler_prefix.rs"]
mod recovery_handler_prefix;

use recovery_handler_prefix::BeforeAsk;
use vstd::prelude::*;

verus! {

// A ticket cannot restore a different Do, even if its journal slots match.
fn scheduled_failure(
    running: bool, failed: bool, action: Option<u16>,
    slots: (Option<u16>, Option<u16>), input: u16, output: u16,
    ticket: (u16, u16), failure: (u16, u16),
) -> (ok: bool)
    ensures ok == ((running || failed) && action == Some(ticket.0)
        && slots == (Some(input), Some(output)) && ticket == failure),
{
    recovery_handler_prefix::restorable(running, failed, action, failure.0)
        && recovery_handler_prefix::ticket_fits(slots, input, output, ticket, failure)
}

spec fn excludes(row: BeforeAsk, handler: u16, body: Option<u16>, ask: u16, seq: u64) -> bool {
    match row {
        BeforeAsk::Started(s) => s != handler && body != Some(s),
        BeforeAsk::Succeeded(s) => body.is_none() || s != handler,
        BeforeAsk::Deadline(s, at) => s != ask || at != seq,
        BeforeAsk::Other(keeps) => !keeps,
    }
}

// The production iterator's all-rows condition over any length of projected
// prefix. The final Ask is supplied separately, as in split_last().
fn candidate(handler: u16, body: Option<u16>, ask: u16, seq: u64, rows: &[BeforeAsk]) -> (ok: bool)
    ensures ok == ((ask == handler || body == Some(ask))
        && forall|j: int| 0 <= j < rows@.len() ==> !excludes(#[trigger] rows@[j], handler, body, ask, seq)),
{
    if !recovery_handler_prefix::on_route(handler, body, ask) {
        return false;
    }
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            ask == handler || body == Some(ask),
            forall|j: int| 0 <= j < i ==> !excludes(#[trigger] rows@[j], handler, body, ask, seq),
        decreases rows@.len() - i,
    {
        if !recovery_handler_prefix::precedes_ask(handler, body, ask, seq, rows[i]) {
            assert(excludes(rows@[i as int], handler, body, ask, seq));
            return false;
        }
        i += 1;
    }
    true
}

}
