#[path = "../../crates/vb_storage/src/ticket_guard.rs"]
mod ticket_guard;
use vstd::prelude::*;
verus! {
struct Timer {
    next: u16, start: u64, deadline: u64, version: bool, generation: bool,
    owner: bool, size: bool, key: bool, digest: bool,
}

/// Even an arbitrary chain cannot wrap back to an earlier attempt.
/// Every accepted timer yields an attempt admissible to the register.
fn retry_chain(rows: Vec<Timer>, run: u16, initial: u16, capacity: u16, maximum: u16, delay: u64) -> (cut: usize)
    ensures cut <= rows@.len(),
        cut > 0 ==> initial + cut <= capacity <= maximum,
        forall|j: int| 0 <= j < cut ==> (#[trigger] rows@[j]).next == initial + j + 1
            && rows@[j].start < rows@[j].deadline <= rows@[j].start + delay
            && rows@[j].key && rows@[j].digest && rows@[j].size
            && rows@[j].owner && rows@[j].version && rows@[j].generation,
{
    let mut i = 0usize;
    let mut current = initial;
    while i < rows.len()
        invariant i <= rows@.len(), current == initial + i,
            i > 0 ==> current <= capacity <= maximum,
            forall|j: int| 0 <= j < i ==> (#[trigger] rows@[j]).next == initial + j + 1
                && rows@[j].start < rows@[j].deadline <= rows@[j].start + delay
                && rows@[j].key && rows@[j].digest && rows@[j].size
                && rows@[j].owner && rows@[j].version && rows@[j].generation,
        decreases rows@.len() - i,
    {
        let t = &rows[i];
        if !ticket_guard::in_capacity(run,current,capacity)
            || !ticket_guard::successor(current,t.next,capacity,maximum)
            || !ticket_guard::timely(t.start,t.deadline,delay)
            || !ticket_guard::attested(t.version,t.generation,t.owner,t.size,t.key,t.digest) { return i; }
        current = t.next;
        let valid = ticket_guard::in_capacity(run,current,capacity);
        assert(valid);
        i += 1;
    }
    i
}
}
