use super::super::charge::{entry_bytes, within};

#[test]
fn saturate_one_entry_but_never_saturate_store_usage() {
    const MAX: u64 = u64::MAX;
    // A saturated charge fits a MAX budget only when the store is empty.
    // Check both stages: a refused total alone can hide an incorrect charge.
    for (row, charge, total) in [
        ([0, MAX, 2, 0, MAX], MAX, Some(MAX)),
        ([0, MAX, 2, 1, MAX], MAX, None),
        ([1, MAX, 1, 0, MAX], MAX, Some(MAX)),
        ([1, MAX, 1, 1, MAX], MAX, None),
        ([MAX - 1, 1, 1, 0, MAX - 1], MAX, None),
        ([1, 0, 0, 1, 1], 1, None),
        ([1, 0, 1, 1, 3], 1, Some(2)),
    ] {
        let [entry, count, unit, used, limit] = row;
        let bytes = entry_bytes(entry, count, unit);
        assert_eq!(bytes, charge, "entry_bytes {row:?}");
        assert_eq!(within(used, bytes, limit), total, "within {row:?}");
    }
}
