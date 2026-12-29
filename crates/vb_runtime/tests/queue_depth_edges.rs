#[path = "../src/shard/queue_depth.rs"]
mod queue_depth;

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

use queue_depth::{one_less, one_more, tighter};

#[test]
fn zero_cap_blocks_the_first_entry_but_one_allows_an_insert_and_removal()
-> test_assertions::TestResult {
    check_assert_eq!(one_less(0), Some(0));
    for other in [None, Some(1)] {
        check_assert_eq!(one_more(0, tighter(other, Some(0))), None);
        check_assert_eq!(one_more(0, tighter(Some(0), other)), None);
    }
    let first = one_more(0, tighter(None, Some(1))).ok_or("one slot available")?;
    check_assert_eq!(first, 1);
    check_assert_eq!(one_more(first, tighter(Some(1), None)), None);
    check_assert_eq!(one_less(first), None);
    Ok(())
}

#[test]
fn final_slot_can_be_reused_but_unlimited_depth_cannot_wrap() -> test_assertions::TestResult {
    let full = u32::MAX;
    let last = full.checked_sub(1).ok_or("missing predecessor")?;
    check_assert_eq!(one_more(last, tighter(Some(full), Some(last))), None);
    let limit = tighter(Some(full), None);
    let admitted = one_more(last, limit).ok_or("last representable slot")?;
    check_assert_eq!(admitted, full);
    check_assert_eq!(one_more(admitted, tighter(None, None)), None);
    let released = one_less(admitted).ok_or("queue still has entries")?;
    check_assert_eq!(released, last);
    check_assert_eq!(one_more(released, limit), Some(full));
    Ok(())
}
