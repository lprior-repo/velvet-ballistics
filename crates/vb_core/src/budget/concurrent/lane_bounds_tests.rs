use super::lane_bounds::{forward, inside, nonempty, stops};

#[test]
fn lane_edges_distinguish_membership_stop_and_count() {
    let max = usize::MAX;
    // A stop is exact equality, independent of direction and branch count.
    for ((start, step, join, count), expected) in [
        ((0, 0, max, 0), (true, false, false, false)),
        ((0, 1, max, max), (true, true, false, true)),
        ((0, 1, 1, 1), (true, false, true, true)),
        ((0, 2, 1, 1), (true, false, false, true)),
        ((max, 0, 0, 0), (false, false, true, false)),
        ((max, max, max, max), (false, false, true, true)),
        ((0, 1, 254, 0), (true, true, false, false)),
    ] {
        let actual = (
            forward(start, join),
            inside(start, step, join),
            stops(step, join),
            nonempty(count),
        );
        assert_eq!(actual, expected, "{start} {step} {join} {count}");
    }
}
