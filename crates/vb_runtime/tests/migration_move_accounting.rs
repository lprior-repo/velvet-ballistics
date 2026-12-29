//! Exercise the production move arithmetic without allocating queues of size usize::MAX.
#[path = "../src/shard/types/migration/move_kernel.rs"]
mod move_kernel;

use move_kernel::{
    Moved, Side, Target, holds_depth, is_restored, may_begin, moved, place_for, to_give_back,
};

fn outcome(
    original: usize,
    incoming: usize,
    collected: usize,
    staged: usize,
) -> (Moved, Option<usize>) {
    let target = side(true, original, collected, 0);
    let source = side(true, incoming, 0, staged);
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

fn side(fenced: bool, original: usize, waiting: usize, staged: usize) -> Side {
    Side {
        fenced,
        original,
        waiting,
        staged,
    }
}

#[test]
fn move_requires_both_fences_and_the_exact_staged_plan() {
    let target = side(true, 3, 3, 0);
    let source = side(true, 2, 0, 2);
    let ready = |to, from| may_begin(to, from, true, Some(2));
    assert!(ready(target, source));
    assert!(!ready(side(false, 3, 3, 0), source));
    assert!(!ready(target, side(false, 2, 0, 2)));
    assert!(!ready(side(true, 3, 4, 0), source));
    assert!(!ready(target, side(true, 2, 1, 2)));
    assert!(!ready(target, side(true, 2, 0, 1)));
    assert!(!may_begin(target, source, false, Some(2)));
    assert!(!may_begin(target, source, true, None));
    assert!(!may_begin(target, source, true, Some(3)));
}

#[test]
fn rollback_requires_original_count_and_empty_staging() {
    let restored = Side {
        fenced: true,
        original: 2,
        waiting: 2,
        staged: 0,
    };
    assert!(is_restored(restored));
    assert!(!is_restored(Side {
        staged: 1,
        ..restored
    }));
    for waiting in [1, 3] {
        assert!(!is_restored(Side {
            waiting,
            ..restored
        }));
    }
}

#[test]
fn destination_index_is_exclusive_but_queue_depth_is_inclusive() {
    assert_eq!(place_for(0, 0, 2), Target::Itself);
    assert_eq!(place_for(0, 1, 2), Target::Other);
    assert_eq!(place_for(0, 2, 2), Target::Missing);
    assert!(holds_depth(2, 2));
    assert!(!holds_depth(3, 2));
    assert!(holds_depth(u32::MAX, u32::MAX));
}
