#[path = "../../crates/vb_ipc/src/frame_size.rs"]
mod frame_size;

use vstd::prelude::*;

verus! {

pub enum End { Refused, Complete, Closed }

/// A connection reads one frame, however the client cuts it into pieces:
/// `arrivals` holds what lies ready at each read. The header names a payload of
/// `payload` bytes. The buffer never holds more than the header and the largest
/// payload, and of a frame whose payload is too long nothing is read but the
/// header.
fn read_frame(arrivals: &[usize], magic: usize, header: usize, payload: usize, limit: usize)
    -> (out: (usize, End))
    requires 0 < magic <= header, header + limit <= usize::MAX,
    ensures
        out.0 <= header + limit,
        payload > limit ==> out.0 <= header && !(out.1 is Complete),
        out.1 is Complete ==> payload <= limit && out.0 == header + payload,
        out.1 is Refused ==> payload > limit,
{
    let mut buffered: usize = 0;
    let mut i: usize = 0;
    while i < arrivals.len()
        invariant
            i <= arrivals@.len(), 0 < magic <= header, header + limit <= usize::MAX,
            buffered <= header || (payload <= limit && buffered <= header + payload),
        decreases arrivals@.len() - i,
    {
        let wanted = if buffered < magic {
            frame_size::missing(buffered, magic)
        } else if buffered < header {
            frame_size::missing(buffered, header)
        } else {
            if !frame_size::admitted(payload, limit) {
                return (buffered, End::Refused);
            }
            match frame_size::total(header, payload) {
                Some(total) => frame_size::missing(buffered, total),
                None => { assert(false); return (buffered, End::Refused); },
            }
        };
        if wanted == 0 {
            return (buffered, End::Complete);
        }
        buffered += if arrivals[i] < wanted { arrivals[i] } else { wanted };
        i += 1;
    }
    (buffered, End::Closed)
}

/// No length that a header can carry wraps, under any limit that leaves room
/// for the header.
fn never_wraps(header: usize, payload: usize, limit: usize) -> (out: Option<usize>)
    requires header + limit <= usize::MAX,
    ensures payload <= limit ==> out is Some, payload > limit ==> out is None,
        out matches Some(total) ==> total >= header && total - header == payload,
{
    if frame_size::admitted(payload, limit) { frame_size::total(header, payload) } else { None }
}

/// Each decoded command carries its own bound. A bad decode or oversized
/// payload is never counted, regardless of earlier successful commands.
fn permitted_commands(commands: &[Option<(usize, usize)>]) -> (count: usize)
    ensures count <= commands.len(),
        count == commands.len() <==> forall|j: int| 0 <= j < commands.len() ==>
            match #[trigger] commands@[j] { Some((n, cap)) => n <= cap, None => false },
{
    let mut i = 0usize;
    let mut count = 0usize;
    while i < commands.len()
        invariant
            count <= i <= commands.len(),
            count == i <==> forall|j: int| 0 <= j < i ==>
                match #[trigger] commands@[j] { Some((n, cap)) => n <= cap, None => false },
        decreases commands.len() - i,
    {
        if let Some((n, cap)) = commands[i] {
            if frame_size::admitted(n, cap) { count += 1; }
        }
        i += 1;
    }
    count
}
/// The unique complete cut of an admitted payload is within the limit.
/// A longer read, even if itself within the limit, cannot complete it twice.
fn unique_cut(declared: usize, first: usize, later: usize, limit: usize) -> (ok: bool)
    requires first < later,
    ensures ok == (first <= limit && first == declared), ok ==> later != declared,
{
    let complete = frame_size::complete(first, declared);
    let second = frame_size::complete(later, declared);
    assert(!(complete && second));
    complete && frame_size::admitted(declared, limit)
}
}
