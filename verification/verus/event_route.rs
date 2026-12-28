#[path = "../../crates/vb_storage/src/event_route.rs"]
mod event_route;
use event_route::{JournalRecordCategory as Kind, LegacyEventCategory as Old};
use vstd::prelude::*;
verus! {
struct Event { run: bool, step: bool, action: bool, wait: bool, metadata: bool, deadline: bool, tenant: bool, carrier: bool }
spec fn changes(e: Event) -> bool { !e.metadata && !e.deadline && !e.tenant && !e.carrier }

/// The last state change is stable under any suffix of diagnostic events.
/// Over the old alphabet both dispatchers agree even on overlapping inputs.
fn latest(events: Vec<Event>) -> (end: usize)
    ensures end <= events@.len(),
        end > 0 ==> changes(events@[end-1]),
        forall|j: int| end <= j < events@.len() ==> !changes(#[trigger] events@[j]),
{
    let mut i = events.len();
    while i > 0
        invariant i <= events@.len(),
            forall|j: int| i <= j < events@.len() ==> !changes(#[trigger] events@[j]),
        decreases i,
    {
        let e = &events[i-1];
        let old = event_route::legacy_route(e.run,e.step,e.action);
        let current = event_route::route(e.carrier,e.run,e.step,e.action,e.wait,e.metadata,false);
        assert(!e.carrier ==> ((old is Run) == (current == Some(Kind::Run))
            && (old is Step) == (current == Some(Kind::Step))
            && (old is Action) == (current == Some(Kind::Action))
            && (old is Wait && e.wait ==> current == Some(Kind::WaitAsk))));
        if event_route::affects_state(e.metadata,e.deadline,e.tenant,e.carrier) { return i; }
        i -= 1;
    }
    i
}
}
