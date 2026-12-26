#[path = "../../crates/vb_core/src/frame/dimensions.rs"]
mod dimensions;

use dimensions::Shape;
use vstd::prelude::*;

verus! {

pub struct Frame {
    pub pc: u16,
    pub steps: u16,
    pub slots: u16,
}

spec fn sound(frame: Frame) -> bool {
    frame.pc < frame.steps
}

pub struct Run {
    pub first: u16,
    pub steps: u16,
    pub slots: u16,
}

/// Serves runs one after another as the frame pool does: use the frame again if
/// it fits, else make one. The program counter always names a step of the frame,
/// and a run is served exactly when its own shape is legal.
fn serve(runs: &[Run], start: Frame) -> (served: usize)
    requires sound(start),
    ensures served <= runs@.len(),
        served < runs@.len() ==> runs@[served as int].first >= runs@[served as int].steps,
        forall|k: int| 0 <= k < served ==> (#[trigger] runs@[k]).first < runs@[k].steps,
{
    let mut frame = start;
    let mut i: usize = 0;
    while i < runs.len()
        invariant
            i <= runs@.len(), sound(frame),
            forall|k: int| 0 <= k < i ==> (#[trigger] runs@[k]).first < runs@[k].steps,
        decreases runs@.len() - i,
    {
        let run = &runs[i];
        match dimensions::reuse(run.first, run.steps, run.slots, frame.steps, frame.slots) {
            Shape::Fits => {
                assert(frame.steps == run.steps && frame.slots == run.slots);
                frame.pc = run.first;
            },
            _ => match dimensions::fresh(run.first, run.steps) {
                Shape::Fits => frame = Frame { pc: run.first, steps: run.steps, slots: run.slots },
                _ => return i,
            },
        }
        i += 1;
    }
    i
}

}
