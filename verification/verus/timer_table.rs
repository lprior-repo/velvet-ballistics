// Only the Verus loop invariants use expression attributes.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/vb_runtime/src/shard/timer_table.rs"]
mod timer_table;

use core::cmp::Ordering;
use vstd::prelude::*;

verus! {

/// A timer: when it is due and whose it is.
#[derive(Clone, Copy)]
pub struct Timer {
    pub deadline: u64,
    pub run: u64,
}

pub enum Move { Set(Timer), Remove(u64) }

spec fn before(a: Timer, b: Timer) -> bool {
    a.deadline < b.deadline || (a.deadline == b.deadline && a.run < b.run)
}

/// The first `len` places of the table, which are the ones in use.
spec fn timers(table: Seq<Option<Timer>>, len: int) -> Seq<Timer> {
    Seq::new(len as nat, |i: int| table[i]->0)
}

spec fn sorted(timers: Seq<Timer>) -> bool {
    forall|i: int, j: int| 0 <= i < j < timers.len() ==> before(#[trigger] timers[i], #[trigger] timers[j])
}

/// The table holds exactly the timers in `set`, one for each run, in order.
spec fn holds(table: Seq<Option<Timer>>, len: int, set: Map<u64, u64>) -> bool {
    &&& 0 <= len <= table.len()
    &&& forall|i: int| 0 <= i < len ==> #[trigger] table[i] is Some
    &&& forall|i: int| len <= i < table.len() ==> #[trigger] table[i] is None
    &&& sorted(timers(table, len))
    &&& forall|i: int| 0 <= i < len ==> set.contains_key((#[trigger] table[i])->0.run)
        && set[table[i]->0.run] == table[i]->0.deadline
    &&& forall|run: u64| #[trigger] set.contains_key(run)
        ==> exists|i: int| 0 <= i < len && (#[trigger] table[i])->0.run == run
}

fn compare(a: u64, b: u64) -> (out: Ordering)
    ensures out == (if a < b { Ordering::Less } else if a == b { Ordering::Equal } else { Ordering::Greater }),
{
    if a < b { Ordering::Less } else if a == b { Ordering::Equal } else { Ordering::Greater }
}

/// `position` in production.
fn find(table: &[Option<Timer>], run: u64) -> (out: Option<usize>)
    ensures
        out matches Some(at) ==> at < table@.len() && table@[at as int] is Some && table@[at as int]->0.run == run,
        out is None ==> forall|i: int| 0 <= i < table@.len() && (#[trigger] table@[i]) is Some
            ==> table@[i]->0.run != run,
{
    let mut i: usize = 0;
    while i < table.len()
        invariant
            i <= table@.len(),
            forall|j: int| 0 <= j < i && (#[trigger] table@[j]) is Some ==> table@[j]->0.run != run,
        decreases table@.len() - i,
    {
        if let Some(timer) = table[i] {
            if timer.run == run {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// `filter` and `count` in production: the number of other timers that come
/// first is the place of the new one among them.
fn rank(table: &[Option<Timer>], len: Ghost<int>, own: Ghost<int>, new: Timer) -> (out: usize)
    requires
        0 <= len@ <= table@.len(),
        0 <= own@ <= len@,
        forall|i: int| 0 <= i < len@ ==> #[trigger] table@[i] is Some,
        forall|i: int| len@ <= i < table@.len() ==> #[trigger] table@[i] is None,
        forall|i: int| 0 <= i < len@ ==> ((#[trigger] table@[i])->0.run == new.run <==> i == own@),
        sorted(timers(table@, len@)),
    ensures
        out <= (if own@ < len@ { len@ - 1 } else { len@ }),
        forall|i: int| 0 <= i < len@ && i != own@
            ==> (before((#[trigger] table@[i])->0, new) <==> (if i < own@ { i < out } else { i <= out })),
{
    let mut count: usize = 0;
    let mut i: usize = 0;
    while i < table.len()
        invariant
            i <= table@.len(),
            0 <= len@ <= table@.len(), 0 <= own@ <= len@,
            forall|j: int| 0 <= j < len@ ==> #[trigger] table@[j] is Some,
            forall|j: int| len@ <= j < table@.len() ==> #[trigger] table@[j] is None,
            forall|j: int| 0 <= j < len@ ==> ((#[trigger] table@[j])->0.run == new.run <==> j == own@),
            sorted(timers(table@, len@)),
            count <= (if own@ < i && own@ < len@ { i - 1 } else { i as int }),
            count <= (if own@ < len@ { len@ - 1 } else { len@ }),
            forall|j: int| 0 <= j < i && j < len@ && j != own@
                ==> (before((#[trigger] table@[j])->0, new) <==> (if j < own@ { j < count } else { j <= count })),
        decreases table@.len() - i,
    {
        if let Some(other) = table[i] {
            if other.run != new.run
                && timer_table::comes_before(compare(other.deadline, new.deadline), other.run, new.run)
            {
                proof {
                    // All the others so far come first too, so the count is exact.
                    assert forall|j: int| 0 <= j < i && j != own@ implies
                        before((#[trigger] table@[j])->0, new) by {
                        assert(before(timers(table@, len@)[j], timers(table@, len@)[i as int]));
                    }
                    assert(i > 0 ==> table@[i - 1] is Some);
                    assert(i > 1 ==> table@[i - 2] is Some);
                    assert(count == if own@ < i { i - 1 } else { i as int });
                }
                count += 1;
            }
        }
        i += 1;
    }
    count
}

/// The second table: whose timer it is and at which step, in no order.
#[derive(Clone, Copy)]
pub struct Owner {
    pub run: u64,
    pub step: u16,
}

spec fn owned(steps: Seq<Option<Owner>>, len: int, set: Map<u64, u64>) -> bool {
    &&& 0 <= len <= steps.len()
    &&& forall|i: int| 0 <= i < len ==> #[trigger] steps[i] is Some && set.contains_key(steps[i]->0.run)
    &&& forall|i: int| len <= i < steps.len() ==> #[trigger] steps[i] is None
    &&& forall|i: int, j: int| 0 <= i < j < len ==> (#[trigger] steps[i])->0.run != (#[trigger] steps[j])->0.run
    &&& forall|run: u64| #[trigger] set.contains_key(run)
        ==> exists|i: int| 0 <= i < len && (#[trigger] steps[i])->0.run == run
}

fn find_owner(steps: &[Option<Owner>], run: u64) -> (out: Option<usize>)
    ensures
        out matches Some(at) ==> at < steps@.len() && steps@[at as int] is Some && steps@[at as int]->0.run == run,
        out is None ==> forall|i: int| 0 <= i < steps@.len() && (#[trigger] steps@[i]) is Some
            ==> steps@[i]->0.run != run,
{
    let mut i: usize = 0;
    while i < steps.len()
        invariant
            i <= steps@.len(),
            forall|j: int| 0 <= j < i && (#[trigger] steps@[j]) is Some ==> steps@[j]->0.run != run,
        decreases steps@.len() - i,
    {
        if let Some(owner) = steps[i] {
            if owner.run == run {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

/// Where an entry stood before `put` moved it.
spec fn source(i: int, from: int, to: int) -> int {
    let k = if i < to { i } else { i - 1 };
    if k < from { k } else { k + 1 }
}

proof fn put_keeps_order(table: Seq<Option<Timer>>, len: int, from: int, to: int, timer: Timer, set: Map<u64, u64>)
    requires
        holds(table, len, set),
        0 <= from <= len, from < table.len(),
        0 <= to <= (if from < len { len - 1 } else { len }),
        forall|i: int| 0 <= i < len ==> ((#[trigger] table[i])->0.run == timer.run <==> i == from),
        forall|i: int| 0 <= i < len && i != from
            ==> (before((#[trigger] table[i])->0, timer) <==> (if i < from { i < to } else { i <= to })),
    ensures
        holds(table.remove(from).insert(to, Some(timer)), if from < len { len } else { len + 1 },
            set.insert(timer.run, timer.deadline)),
{
    let next = table.remove(from).insert(to, Some(timer));
    let more = if from < len { len } else { len + 1 };
    let after = set.insert(timer.run, timer.deadline);
    assert forall|i: int| 0 <= i < next.len() && i != to implies
        #[trigger] next[i] == table[source(i, from, to)] by {}
    assert(next[to] == Some(timer));
    assert forall|i: int, j: int| 0 <= i < j < more implies
        before(#[trigger] timers(next, more)[i], #[trigger] timers(next, more)[j]) by
    {
        let a = source(i, from, to);
        let b = source(j, from, to);
        if i != to && j != to {
            assert(before(timers(table, len)[a], timers(table, len)[b]));
        } else if i == to {
            assert(table[b] is Some);
        } else {
            assert(table[a] is Some);
        }
    }
    assert forall|run: u64| #[trigger] after.contains_key(run) implies
        exists|i: int| 0 <= i < more && (#[trigger] next[i])->0.run == run by
    {
        if run == timer.run {
            assert(next[to]->0.run == run);
        } else {
            assert(set.contains_key(run));
            let k = choose|k: int| 0 <= k < len && (#[trigger] table[k])->0.run == run;
            let r = if k < from { k } else { k - 1 };
            let i = if r < to { r } else { r + 1 };
            assert(source(i, from, to) == k);
            assert(next[i]->0.run == run);
        }
    }
}

/// `AdmittedTimers::insert`: a new timer, or a new deadline for the run's own.
fn set_timer(
    entries: &mut [Option<Timer>], steps: &mut [Option<Owner>], len: usize, timer: Timer, step: u16,
    set: Ghost<Map<u64, u64>>,
) -> (out: Option<usize>)
    requires holds(old(entries)@, len as int, set@), owned(old(steps)@, len as int, set@),
    ensures
        final(entries)@.len() == old(entries)@.len(), final(steps)@.len() == old(steps)@.len(),
        match out {
            Some(more) => {
                &&& holds(final(entries)@, more as int, set@.insert(timer.run, timer.deadline))
                &&& owned(final(steps)@, more as int, set@.insert(timer.run, timer.deadline))
            },
            None => final(entries)@ == old(entries)@ && final(steps)@ == old(steps)@
                && !set@.contains_key(timer.run) && (len == old(entries)@.len() || len == old(steps)@.len()),
        },
{
    let entry_at = find(entries, timer.run);
    let step_at = find_owner(steps, timer.run);
    if entry_at.is_none() && (len >= entries.len() || len >= steps.len()) {
        return None;
    }
    proof { one_place(entries@, len as int, set@, timer.run); }
    let Some((from, place, more)) = timer_table::places(entry_at, step_at, len) else {
        assert(false);
        return None;
    };
    let to = rank(entries, Ghost(len as int), Ghost(from as int), timer);
    proof { put_keeps_order(entries@, len as int, from as int, to as int, timer, set@); }
    let done = timer_table::put(entries, from, to, timer);
    assert(done);
    let ghost before_steps = steps@;
    steps[place] = Some(Owner { run: timer.run, step });
    proof {
        let after = set@.insert(timer.run, timer.deadline);
        assert forall|run: u64| #[trigger] after.contains_key(run) implies
            exists|i: int| 0 <= i < more && (#[trigger] steps@[i])->0.run == run by
        {
            if run == timer.run {
                assert(steps@[place as int]->0.run == run);
            } else {
                assert(set@.contains_key(run));
                let k = choose|k: int| 0 <= k < len && (#[trigger] before_steps[k])->0.run == run;
                assert(steps@[k]->0.run == run);
            }
        }
    }
    Some(more)
}

/// `AdmittedTimers::remove`: only the timer of this run goes.
fn remove_timer(
    entries: &mut [Option<Timer>], steps: &mut [Option<Owner>], len: usize, run: u64,
    set: Ghost<Map<u64, u64>>,
) -> (out: Option<usize>)
    requires holds(old(entries)@, len as int, set@), owned(old(steps)@, len as int, set@),
    ensures
        final(entries)@.len() == old(entries)@.len(), final(steps)@.len() == old(steps)@.len(),
        out is Some <==> set@.contains_key(run),
        match out {
            Some(less) => {
                &&& holds(final(entries)@, less as int, set@.remove(run))
                &&& owned(final(steps)@, less as int, set@.remove(run))
            },
            None => final(entries)@ == old(entries)@ && final(steps)@ == old(steps)@,
        },
{
    let entry_at = find(entries, run);
    let step_at = find_owner(steps, run);
    proof { one_place(entries@, len as int, set@, run); }
    let (Some(at), Some(place)) = (entry_at, step_at) else { return None; };
    let ghost table = entries@;
    let ghost owners = steps@;
    let left = len - 1;
    let done = timer_table::take(entries, at, len);
    let also = timer_table::take_unordered(steps, place, len);
    assert(done && also);
    proof {
        let after = set@.remove(run);
        assert forall|i: int| 0 <= i < left implies
            #[trigger] entries@[i] == table[if i < at { i } else { i + 1 }] by {}
        assert forall|i: int, j: int| 0 <= i < j < left implies
            before(#[trigger] timers(entries@, left as int)[i], #[trigger] timers(entries@, left as int)[j]) by
        {
            let a = if i < at { i } else { i + 1 };
            let b = if j < at { j } else { j + 1 };
            assert(before(timers(table, len as int)[a], timers(table, len as int)[b]));
        }
        assert forall|other: u64| #[trigger] after.contains_key(other) implies
            exists|i: int| 0 <= i < left && (#[trigger] entries@[i])->0.run == other by
        {
            assert(set@.contains_key(other));
            let k = choose|k: int| 0 <= k < len && (#[trigger] table[k])->0.run == other;
            assert(entries@[if k < at { k } else { k - 1 }]->0.run == other);
        }
        assert forall|other: u64| #[trigger] after.contains_key(other) implies
            exists|i: int| 0 <= i < left && (#[trigger] steps@[i])->0.run == other by
        {
            assert(set@.contains_key(other));
            let k = choose|k: int| 0 <= k < len && (#[trigger] owners[k])->0.run == other;
            assert(steps@[if k == left { place as int } else { k }]->0.run == other);
        }
    }
    Some(left)
}

/// Timers are set, moved and removed in any order. The table then holds exactly
/// the timers that were set last for each run and not removed, and the first of
/// them is due before all the others.
fn serve(entries: &mut [Option<Timer>], steps: &mut [Option<Owner>], moves: &[Move])
    -> (out: (Option<Timer>, Ghost<Map<u64, u64>>))
    requires
        forall|i: int| 0 <= i < old(entries)@.len() ==> #[trigger] old(entries)@[i] is None,
        forall|i: int| 0 <= i < old(steps)@.len() ==> #[trigger] old(steps)@[i] is None,
    ensures
        out.0 is None <==> out.1@ =~= Map::empty(),
        out.0 matches Some(first) ==> out.1@.contains_key(first.run) && out.1@[first.run] == first.deadline
            && forall|run: u64| #[trigger] out.1@.contains_key(run) && run != first.run
                ==> before(first, Timer { deadline: out.1@[run], run }),
{
    let ghost mut set: Map<u64, u64> = Map::empty();
    let mut len: usize = 0;
    let mut i: usize = 0;
    while i < moves.len()
        invariant i <= moves@.len(), holds(entries@, len as int, set), owned(steps@, len as int, set),
        decreases moves@.len() - i,
    {
        match &moves[i] {
            Move::Set(timer) => {
                if let Some(more) = set_timer(entries, steps, len, *timer, 0, Ghost(set)) {
                    len = more;
                    proof { set = set.insert(timer.run, timer.deadline); }
                }
            },
            Move::Remove(run) => {
                if let Some(less) = remove_timer(entries, steps, len, *run, Ghost(set)) {
                    len = less;
                    proof { set = set.remove(*run); }
                }
            },
        }
        i += 1;
    }
    let first = match entries.first() { Some(first) => *first, None => None };
    proof {
        if let Some(timer) = first {
            assert(entries@[0] == first && len > 0);
            assert forall|run: u64| #[trigger] set.contains_key(run) && run != timer.run implies
                before(timer, Timer { deadline: set[run], run }) by
            {
                let k = choose|k: int| 0 <= k < len && (#[trigger] entries@[k])->0.run == run;
                assert(before(timers(entries@, len as int)[0], timers(entries@, len as int)[k]));
            }
        }
    }
    (first, Ghost(set))
}

/// Runs that ask for a timer, each with whether it has one. No run that has a
/// timer is refused, the table never goes over its capacity, and a new timer
/// that is let in always finds a place.
fn let_in(asks: &[bool], capacity: usize, table: usize) -> (out: usize)
    ensures out <= capacity, out <= table,
{
    let mut used: usize = 0;
    let mut i: usize = 0;
    while i < asks.len()
        invariant i <= asks@.len(), used <= capacity, used <= table,
        decreases asks@.len() - i,
    {
        let may = timer_table::may_set(asks[i], used, capacity, table);
        assert(asks@[i as int] ==> may);
        if may && !asks[i] {
            let place = timer_table::places(None, None, used);
            assert(place == Some((used, used, (used + 1) as usize)) && used < table);
            if let Some((_, _, more)) = place { used = more; }
        }
        i += 1;
    }
    used
}

/// A run stands at one place of the ordered table at most.
proof fn one_place(table: Seq<Option<Timer>>, len: int, set: Map<u64, u64>, run: u64)
    requires holds(table, len, set),
    ensures forall|i: int, j: int| 0 <= i < len && 0 <= j < len && i != j
        ==> !((#[trigger] table[i])->0.run == run && (#[trigger] table[j])->0.run == run),
{
    assert forall|i: int, j: int| 0 <= i < len && 0 <= j < len && i != j implies
        !((#[trigger] table[i])->0.run == run && (#[trigger] table[j])->0.run == run) by
    {
        let all = timers(table, len);
        if i < j { assert(before(all[i], all[j])); } else { assert(before(all[j], all[i])); }
    }
}

}
