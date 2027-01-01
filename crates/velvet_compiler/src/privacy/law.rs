//! Compartment algebra used by the offline whole-program information flow checker.
#![forbid(unsafe_code)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == (left | right),
))]
pub(crate) fn join(left: u64, right: u64) -> u64 {
    left | right
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r == ((label & clearance) == label),
))]
pub(crate) fn permits(label: u64, clearance: u64) -> bool {
    label & clearance == label
}

#[cfg(verus_keep_ghost)]
verus! {

spec fn union(labels: Seq<u64>, n: nat) -> u64
    recommends
        n <= labels.len(),
    decreases n,
{
    if n == 0 {
        0
    } else {
        union(labels, (n - 1) as nat) | labels[n - 1]
    }
}

proof fn split(a: u64, b: u64, sink: u64)
    requires
        ((a | b) & sink) == (a | b),
    ensures
        (a & sink) == a,
        (b & sink) == b,
{
    assert(((a | b) & sink) == (a | b) ==> ((a & sink) == a && (b & sink) == b)) by (bit_vector);
}

proof fn covers(labels: Seq<u64>, n: nat, index: int, sink: u64)
    requires
        0 <= index < n <= labels.len(),
        (union(labels, n) & sink) == union(labels, n),
    ensures
        (labels[index] & sink) == labels[index],
    decreases n,
{
    split(union(labels, (n - 1) as nat), labels[n - 1], sink);
    if index < n - 1 {
        covers(labels, (n - 1) as nat, index, sink);
    }
}

// A source includes its complete oracle tape. An observation includes
// control outcomes and lengths. Equal source tapes at the observer's
// level give identical observations for ANY deterministic function.
proof fn two_runs(
    labels: Seq<u64>,
    sink: u64,
    a: Seq<Seq<u8>>,
    b: Seq<Seq<u8>>,
    observe: spec_fn(Seq<Seq<u8>>) -> Seq<u8>,
)
    requires
        a.len() == labels.len(),
        b.len() == labels.len(),
        (union(labels, labels.len()) & sink) == union(labels, labels.len()),
        forall|i: int|
            0 <= i < labels.len() && (#[trigger] labels[i] & sink) == labels[i] ==> a[i] == b[i],
    ensures
        observe(a) == observe(b),
{
    assert forall|i: int| 0 <= i < labels.len() implies a[i] == b[i] by {
        covers(labels, labels.len(), i, sink);
    }
    assert(a =~= b);
}

// The host supplies the complete public alphabet and the finite machine.
// Each step returns a full observation and a successor state index.
spec fn tape(step: spec_fn(nat, nat) -> (Seq<u8>, nat), state: nat, events: Seq<nat>) -> Seq<
    Seq<u8>,
>
    decreases events.len(),
{
    if events.len() == 0 {
        Seq::empty()
    } else {
        let pair = step(state, events[0]);
        seq![pair.0] + tape(step, pair.1, events.drop_first())
    }
}

proof fn trace_equality(
    step: spec_fn(nat, nat) -> (Seq<u8>, nat),
    class: spec_fn(nat) -> nat,
    states: nat,
    width: nat,
    a: nat,
    b: nat,
    events: Seq<nat>,
)
    requires
        a < states,
        b < states,
        class(a) == class(b),
        forall|i: int| 0 <= i < events.len() ==> #[trigger] events[i] < width,
        forall|i: nat, j: nat, e: nat|
            i < states && j < states && e < width && class(i) == class(j) ==> (#[trigger] step(
                i,
                e,
            )).0 == (#[trigger] step(j, e)).0 && step(i, e).1 < states && step(j, e).1 < states
                && class(step(i, e).1) == class(step(j, e).1),
    ensures
        tape(step, a, events) == tape(step, b, events),
    decreases events.len(),
{
    if events.len() != 0 {
        let x = step(a, events[0]);
        let y = step(b, events[0]);
        let rest = events.drop_first();
        assert forall|i: int| 0 <= i < rest.len() implies #[trigger] rest[i] < width by {
            assert(rest[i] == events[i + 1]);
        }
        trace_equality(step, class, states, width, x.1, y.1, rest);
    }
}

} // verus!
