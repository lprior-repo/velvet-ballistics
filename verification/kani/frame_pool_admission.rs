#![forbid(unsafe_code)]

#[path = "../../crates/vb_runtime/src/frame_pool/admission.rs"]
mod admission;
use admission::{Admission, admit, shard_capacity};

#[kani::proof]
fn frame_pool_admission_bounds() {
    let steps: u16 = kani::any();
    let runs: usize = kani::any();
    let direct = admit(steps, runs);
    let valid = (1..=4096).contains(&runs);
    assert_eq!(direct == Admission::BadCapacity, !valid);
    assert_eq!(direct == Admission::NoSteps, valid && steps == 0);
    let capped = shard_capacity(runs);
    assert_eq!(capped, if runs > 4096 { 4096 } else { runs });
    let shard = admit(steps, capped);
    assert_eq!(shard == Admission::Ready, runs != 0 && steps != 0);
    assert_eq!(shard == Admission::BadCapacity, runs == 0);
    kani::cover!(runs == usize::MAX && shard == Admission::Ready, "spill");
    kani::cover!(runs == 4097 && shard == Admission::NoSteps, "invalid shape");
}
