//! Exercise the production move arithmetic without allocating queues of size usize::MAX.
#[path = "../src/shard/types/migration/move_kernel.rs"]
mod move_kernel;

use move_kernel::{Moved, Side, moved, to_give_back};

fn outcome(
    original: usize,
    incoming: usize,
    collected: usize,
    staged: usize,
) -> (Moved, Option<usize>) {
    let target = Side {
        fenced: true,
        original,
        waiting: collected,
        staged: 0,
    };
    let source = Side {
        fenced: true,
        original: incoming,
        waiting: 0,
        staged,
    };
    (moved(target, source), to_give_back(collected, original))
}

#[test]
fn rollback_counts_the_surplus_even_when_the_move_is_incomplete() {
    assert_eq!(outcome(10, 20, 30, 0), (Moved::All, Some(20)));
    assert_eq!(outcome(1, 1, 2, 1), (Moved::Lost, Some(1)));
    assert_eq!(outcome(1, 1, 3, 0), (Moved::Lost, Some(2)));
    assert_eq!(outcome(1, 1, 1, 0), (Moved::Lost, Some(0)));
    assert_eq!(outcome(1, 0, 0, 0), (Moved::Lost, None));
}

#[test]
fn overflow_precedes_staging_and_never_matches_a_wrapped_total() {
    for staged in [0, 1] {
        assert_eq!(outcome(usize::MAX, 1, 0, staged), (Moved::Overflow, None));
    }
}
