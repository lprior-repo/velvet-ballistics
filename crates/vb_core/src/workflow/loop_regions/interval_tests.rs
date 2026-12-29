use super::{compatible, covers};

#[test]
fn closed_regions_include_both_endpoints_and_singletons() {
    let last = u16::MAX;
    assert!(covers(65530, last, 65530));
    assert!(covers(65530, last, last));
    assert!(covers(last, last, last));
    assert!(!covers(65530, last, 65529));
    assert!(!covers(0, 1, 2));
}

#[test]
fn only_disjoint_or_strictly_nested_regions_work_in_either_order() {
    for (a, b, c, d, expected) in [
        (0, 1, 2, 3, true),
        (0, 2, 1, 1, true),
        (0, 0, 0, 0, false),
        (65530, u16::MAX, u16::MAX, u16::MAX, false),
        (0, u16::MAX, 1, u16::MAX, false),
        (0, 2, 0, 1, false),
        (0, 2, 1, 3, false),
    ] {
        assert_eq!(compatible(a, b, c, d), expected, "[{a},{b}] vs [{c},{d}]");
        assert_eq!(compatible(c, d, a, b), expected, "[{c},{d}] vs [{a},{b}]");
    }
}
