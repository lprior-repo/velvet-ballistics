use super::super::page_kernel::{page_end, progresses, within};

#[test]
fn page_end_caps_wide_sums_independently_of_progress_and_limit()
-> crate::test_assertions::TestResult {
    // The end is a position, not admission: zero size and over-limit counts
    // still have a well-defined end. The sum fits in u128 on 32/64-bit hosts.
    for row @ [cursor, size, count, limit] in [
        [2, 1, 1, 2],
        [1, 0, 2, 2],
        [1, 1, 1, 1],
        [0, 1, 2, 1],
        [1, 1, 2, 3],
        [1, 2, 2, 2], // short final page without overflow
        [1, usize::MAX, usize::MAX, usize::MAX],
    ] {
        let sum = u128::try_from(cursor)?.saturating_add(u128::try_from(size)?);
        let capped = usize::try_from(sum.min(u128::try_from(count)?))?;
        let expected = (cursor <= count).then_some(capped);
        check_assert_eq!(page_end(cursor, size, count), expected, "{row:?}");
        check_assert_eq!(progresses(size), size > 0, "{row:?}");
        check_assert_eq!(within(count, limit), count <= limit, "{row:?}");
    }
    Ok(())
}
