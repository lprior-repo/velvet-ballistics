use super::gate_preflight::{Decision, decide, remaining};

#[test]
fn maximal_staging_distinguishes_last_slot_full_and_conflict() {
    let max = usize::MAX;
    let slots = remaining(max, 0, 0);
    assert_eq!(decide(false, false, max - 1, slots), Decision::Accept);
    assert_eq!(decide(false, false, max, slots), Decision::Full);

    let empty = remaining(0, 0, 0);
    assert_eq!(decide(false, false, max, empty), Decision::Full);
    assert_eq!(decide(true, true, max, empty), Decision::Conflict);
}
