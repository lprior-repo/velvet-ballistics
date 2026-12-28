#[path = "../../crates/vb_runtime/src/shard/helpers/capacity.rs"]
mod capacity;
#[path = "../../crates/vb_runtime/src/shard/run_table.rs"]
mod run_table;

use vstd::prelude::*;

verus! {

/// Runs that need some steps each, one after the other, on a shard whose limits
/// were accepted. Each run finds a place in the empty table, and the ticks end
/// it: no accepted configuration is one that can never finish a run.
fn finish_all(runs: &[u64], places: usize, most: usize, steps_per_tick: u64) -> (out: usize)
    ensures
        0 < places <= most && steps_per_tick > 0 ==> out == runs@.len(),
        !(0 < places <= most && steps_per_tick > 0) ==> out == 0,
{
    if !capacity::is_usable(places, most) || !capacity::moves_on(steps_per_tick) {
        return 0;
    }
    let mut finished: usize = 0;
    while finished < runs.len()
        invariant finished <= runs@.len(), 0 < places <= most, steps_per_tick > 0,
        decreases runs@.len() - finished,
    {
        let has_place = run_table::has_room(0, places);
        assert(has_place);
        let mut left = runs[finished];
        while left > 0
            invariant steps_per_tick > 0,
            decreases left,
        {
            left = if left > steps_per_tick { left - steps_per_tick } else { 0 };
        }
        finished += 1;
    }
    finished
}

}
