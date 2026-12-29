#[path = "../src/shard/queue_depth.rs"]
mod queue_depth;

use queue_depth::{one_less, one_more, tighter};

#[test]
fn zero_cap_blocks_the_first_entry_but_one_allows_an_insert_and_removal() {
    assert_eq!(one_less(0), Some(0));
    for other in [None, Some(1)] {
        assert_eq!(one_more(0, tighter(other, Some(0))), None);
        assert_eq!(one_more(0, tighter(Some(0), other)), None);
    }
    let first = one_more(0, tighter(None, Some(1))).expect("one slot available");
    assert_eq!(first, 1);
    assert_eq!(one_more(first, tighter(Some(1), None)), None);
    assert_eq!(one_less(first), None);
}

#[test]
fn final_slot_can_be_reused_but_unlimited_depth_cannot_wrap() {
    let full = u32::MAX;
    let last = full - 1;
    assert_eq!(one_more(last, tighter(Some(full), Some(last))), None);
    let limit = tighter(Some(full), None);
    let admitted = one_more(last, limit).expect("last representable slot");
    assert_eq!(admitted, full);
    assert_eq!(one_more(admitted, tighter(None, None)), None);
    let released = one_less(admitted).expect("queue still has entries");
    assert_eq!(released, last);
    assert_eq!(one_more(released, limit), Some(full));
}
