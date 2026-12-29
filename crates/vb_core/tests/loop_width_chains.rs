#![forbid(unsafe_code)]

#[path = "../src/budget/concurrent/loop_width.rs"]
mod loop_width;

use loop_width::{active, passes, width};

#[test]
fn nested_passes_keep_widths_independent_of_activity() {
    let max = u64::MAX;
    // A legacy loop counts one pass even when its concurrent body is inactive.
    // Width uses the raw count and the local slot cap, not the parent's width.
    for ((outer, inner, slots), expected) in [
        ((0, max, 255), (1, max, 0, 255, false)),
        ((max, 0, 255), (max, 1, 255, 0, false)),
        ((1, 1, 0), (1, 1, 0, 0, true)),
        ((max, max, max - 1), (max, max, max - 1, max - 1, true)),
    ] {
        let actual = (
            passes(outer),
            passes(inner),
            width(outer, slots),
            width(inner, slots),
            active(active(true, outer), inner),
        );
        assert_eq!(
            actual, expected,
            "outer={outer} inner={inner} slots={slots}"
        );
    }
}
