#[path = "../../crates/vb_storage/src/queue/writer/pending_room.rs"]
mod pending_room;

use pending_room::{Places, Room};
use vstd::prelude::*;

verus! {
/// A batch plus its retained inputs is admitted only with space for every
/// event and an exact, representable total. Overflow is sticky across rows.
fn reserve(held: usize, capacity: usize, rows: &[u64], inputs: u64) -> (out: Option<u64>)
    ensures
        (out is Some) == (held + rows@.len() <= capacity && total(rows@) + inputs <= u64::MAX),
        out is Some ==> out->Some_0 == total(rows@) + inputs,
{
    let mut i = 0usize;
    let mut sum = Some(0u64);
    while i < rows.len()
        invariant
            i <= rows@.len(),
            (sum is Some) == (total(rows@.take(i as int)) <= u64::MAX),
            sum is Some ==> sum->Some_0 == total(rows@.take(i as int)),
        decreases rows@.len() - i,
    {
        proof {
            let prefix = rows@.take(i as int);
            assert(rows@.take(i + 1) =~= prefix.push(rows@[i as int]));
            total_of_push(prefix, rows@[i as int]);
        }
        sum = pending_room::charge_batch(sum, rows[i]);
        i += 1;
    }
    assert(rows@.take(i as int) =~= rows@);
    let amount = pending_room::charge_batch(sum, inputs);
    match pending_room::places(held, rows.len(), capacity) {
        Places::Free => amount,
        _ => None,
    }
}

pub open spec fn total(items: Seq<u64>) -> int
    decreases items.len(),
{
    if items.len() == 0 { 0 } else { items[0] + total(items.skip(1)) }
}

proof fn total_of_push(items: Seq<u64>, item: u64)
    ensures total(items.push(item)) == total(items) + item,
    decreases items.len(),
{
    if items.len() > 0 {
        assert(items.push(item).skip(1) =~= items.skip(1).push(item));
        total_of_push(items.skip(1), item);
        assert(items.push(item)[0] == items[0]);
    } else {
        assert(items.push(item).skip(1) =~= Seq::<u64>::empty());
        assert(items.push(item)[0] == item);
        assert(total(items.push(item).skip(1)) == 0);
    }
}

/// The journal queue over any mix of arrivals and flushes of its oldest entry.
/// Its byte count is always the exact size of what waits, and neither the count
/// of entries nor the count of bytes ever passes its limit.
fn serve(arrivals: &[Option<u64>], capacity: usize, limit: u64) -> (out: (Ghost<Seq<u64>>, u64))
    ensures out.1 == total(out.0@), out.1 <= limit, out.0@.len() <= capacity,
{
    let mut held: usize = 0;
    let mut bytes: u64 = 0;
    let mut queue: Vec<u64> = Vec::new();
    let mut i: usize = 0;
    while i < arrivals.len()
        invariant i <= arrivals@.len(), held == queue@.len(), held <= capacity,
            bytes == total(queue@), bytes <= limit,
        decreases arrivals@.len() - i,
    {
        match arrivals[i] {
            Some(record) => match (pending_room::places(held, 1, capacity), pending_room::hold(bytes, record, limit)) {
                (Places::Free, Room::Fits(next)) => {
                    proof { total_of_push(queue@, record); }
                    queue.push(record);
                    held = held + 1;
                    bytes = next;
                },
                _ => {},
            },
            None => if queue.len() > 0 {
                let ghost before = queue@;
                let oldest = queue.remove(0);
                assert(queue@ =~= before.skip(1));
                proof { never_negative(queue@); }
                match pending_room::retire(bytes, oldest) {
                    Some(rest) => { bytes = rest; held = held - 1; },
                    None => { assert(false); },
                }
            },
        }
        i += 1;
    }
    (Ghost(queue@), bytes)
}

proof fn never_negative(items: Seq<u64>)
    ensures total(items) >= 0,
    decreases items.len(),
{
    if items.len() > 0 { never_negative(items.skip(1)); }
}

}
