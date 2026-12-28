#[path = "../../crates/vb_runtime/src/shard/helpers/run_order.rs"]
mod run_order;

use run_order::Phase;
use vstd::prelude::*;

verus! {

/// `find_map` in production: the first run that is ready. The run at `place`
/// is ready in every turn; the others are as `phases` says.
fn pick(phases: &Vec<Phase>, place: usize) -> (out: usize)
    requires place < phases@.len(),
    ensures out <= place,
{
    let mut i: usize = 0;
    while i < place
        invariant i <= place < phases@.len(),
        decreases place - i,
    {
        if run_order::is_ready(phases[i]) {
            return i;
        }
        i += 1;
    }
    let own = run_order::is_ready(Phase::Unfinished);
    assert(own);
    place
}

/// A run that has work is served after at most as many turns as runs stand
/// before it, whatever the other runs do and however many turns they want: the
/// served run goes to the end of the line, as in `drive_one_pending_run`.
fn wait_in_line(line: &mut Vec<u64>, turns: &Vec<Vec<Phase>>, place: usize) -> (out: usize)
    requires
        place < old(line)@.len(), place < turns@.len(),
        forall|t: int| 0 <= t < turns@.len() ==> (#[trigger] turns@[t])@.len() == old(line)@.len(),
    ensures
        out <= place, final(line)@.last() == old(line)@[place as int],
{
    let ghost run = line@[place as int];
    let mut at = place;
    let mut turn: usize = 0;
    loop
        invariant
            turn + at <= place, at < line@.len(), line@.len() == old(line)@.len(),
            line@[at as int] == run, run == old(line)@[place as int], place < turns@.len(),
            forall|t: int| 0 <= t < turns@.len() ==> (#[trigger] turns@[t])@.len() == line@.len(),
        decreases at,
    {
        let served = pick(&turns[turn], at);
        let next = line.remove(served);
        line.push(next);
        if served == at {
            assert(line@.last() == run);
            return turn;
        }
        at = at - 1;
        assert(line@[at as int] == run);
        turn += 1;
    }
}

/// A run at rest is not driven, so its question or its call is not made again.
fn a_run_at_rest_is_left_alone(phases: &Vec<Phase>) -> (out: Option<usize>)
    ensures out matches Some(at) ==> at < phases@.len() && !(phases@[at as int] is AtRest),
        out is None ==> forall|i: int| 0 <= i < phases@.len() ==> (#[trigger] phases@[i]) is AtRest,
{
    let mut i: usize = 0;
    while i < phases.len()
        invariant
            i <= phases@.len(),
            forall|k: int| 0 <= k < i ==> (#[trigger] phases@[k]) is AtRest,
        decreases phases@.len() - i,
    {
        if run_order::is_ready(phases[i]) {
            return Some(i);
        }
        i += 1;
    }
    None
}

}
