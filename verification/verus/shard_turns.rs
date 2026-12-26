#[path = "../../crates/vb_runtime/src/shard/turn.rs"]
mod turn;

use turn::{Passed, Waiting, WorkClass};
use vstd::prelude::*;

verus! {

/// Any tick history: what waits at each tick is arbitrary. The counters returned
/// are how many of the last ticks in a row passed over a waiting command, timer
/// and run. A command gives way twice at most, a run `patience` times and a timer
/// once more than that.
fn serve_history(history: &[Waiting], patience: u8) -> (out: (u64, u64, u64))
    requires 2 <= patience < 250,
    ensures
        out.0 <= 2,
        out.1 <= patience + 1,
        out.2 <= patience,
{
    let mut passed = Passed { timer: 0, run: 0 };
    let mut command = 0u64;
    let mut timer = 0u64;
    let mut run = 0u64;
    let mut i: usize = 0;
    while i < history.len()
        invariant
            i <= history@.len(),
            2 <= patience < 250,
            timer == passed.timer,
            run == passed.run,
            command <= 2,
            timer <= patience + 1,
            run <= patience,
            timer > patience ==> run == 0,
            command == 1 ==> timer == 0 || run == 0,
            command == 2 ==> timer <= 1 && run <= 1,
        decreases history@.len() - i,
    {
        let waiting = history[i];
        let served = turn::next_class(passed, waiting, patience);
        let (c, t, r) = match served {
            Some(WorkClass::Command) => (true, false, false),
            Some(WorkClass::Timer) => (false, true, false),
            Some(WorkClass::Run) => (false, false, true),
            None => (false, false, false),
        };
        assert(!waiting.command ==> !c);
        assert(!waiting.timer ==> !t);
        assert(!waiting.run ==> !r);
        assert(!c && !t && !r ==> !waiting.command && !waiting.timer && !waiting.run);
        command = if c || !waiting.command { 0 } else { command + 1 };
        timer = if t || !waiting.timer { 0 } else { timer + 1 };
        run = if r || !waiting.run { 0 } else { run + 1 };
        passed = turn::passed_after(passed, waiting, served);
        i += 1;
    }
    (command, timer, run)
}

}
