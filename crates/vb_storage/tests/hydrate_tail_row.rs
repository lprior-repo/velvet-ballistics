#![forbid(unsafe_code)]

#[path = "../src/recovery/hydrate/tail_kernel.rs"]
mod tail_kernel;

use tail_kernel::{TailRow, tail_row};

#[test]
fn snapshot_coverage_precedes_successor_and_sentinel_checks() {
    // The caller rejects both Covered and Gap, so check the distinction here.
    assert_eq!(tail_row(1, 0, 1), TailRow::Covered);
    assert_eq!(tail_row(254, 255, 256), TailRow::Next);
    let last = u64::MAX;
    assert_eq!(tail_row(last, last - 1, last), TailRow::Covered);
    assert_eq!(tail_row(1, last - 1, last), TailRow::Gap);
    assert_eq!(tail_row(last - 1, last, last), TailRow::Gap);
}
