use super::{Merge, MigrationRunCounts, merge};

fn counts(pending: u32, submissions: u32) -> MigrationRunCounts {
    MigrationRunCounts {
        pending,
        submissions,
        retained_depth: None,
    }
}

#[test]
fn malformed_counts_precede_overflow_and_depth_refusal() {
    let max = u32::MAX;
    for (target, source, depth) in [
        (counts(max - 1, max), counts(max, 0), max),
        (counts(max, 0), counts(1, 2), 1),
        (counts(255, 255), counts(0, 0), 255),
    ] {
        assert_eq!(merge(target, source, Some(depth)), Merge::Broken);
    }
}

#[test]
fn both_totals_fit_exactly_or_overflow_before_the_destination_limit() {
    let max = u32::MAX;
    let half = 1 << 31;
    assert_eq!(
        merge(counts(half - 1, half - 1), counts(half, half), Some(max)),
        Merge::Merged(MigrationRunCounts {
            pending: max,
            submissions: max,
            retained_depth: Some(max),
        })
    );
    assert_eq!(
        merge(counts(max, max), counts(1, 1), Some(1)),
        Merge::TooDeep(max)
    );
    assert_eq!(
        merge(counts(max, max - 1), counts(1, 1), Some(max)),
        Merge::TooDeep(max)
    );
}
