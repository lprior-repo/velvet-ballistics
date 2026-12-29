use super::{put, take, take_unordered};

// Non-Copy entries exercise ownership transfers. A hole may be a live slot
// in the move range or part of the suffix outside the active prefix.
#[test]
fn timer_table_moves_match_sequence_operations() {
    for n in 0..=6 {
        for mask in 0..(1usize << n) {
            let slots: Vec<_> = (0..n)
                .map(|i| (mask & (1 << i) != 0).then(|| i.to_string()))
                .collect();
            for at in (0..=n + 1).chain([usize::MAX]) {
                for end in (0..=n + 1).chain([usize::MAX]) {
                    check_put(&slots, at, end);
                    check_removals(&slots, at, end);
                }
            }
        }
    }
}

// A second removal must only see the caller's prefix, even when the backing
// slice contains occupied slots after a hole left by the first removal.
#[test]
fn timer_moves_preserve_inactive_suffix_across_mixed_removals() {
    let mut slots = [Some(1), Some(2), Some(3)];
    assert!(put(&mut slots, 0, 2, 100));
    assert_eq!(slots, [Some(2), Some(3), Some(100)]);
    assert!(take(&mut slots, 0, 3));
    assert_eq!(slots, [Some(3), Some(100), None]);
    assert!(take_unordered(&mut slots, 0, 2));
    assert_eq!(slots, [Some(100), None, None]);

    let mut slots = [
        Some(1),
        Some(2),
        Some(3),
        Some(4),
        Some(5),
        Some(6),
        Some(7),
        Some(8),
    ];
    assert!(put(&mut slots, 7, 7, 100));
    assert!(take(&mut slots, 3, 4));
    assert!(take_unordered(&mut slots, 5, 6));
    assert_eq!(
        slots,
        [
            Some(1),
            Some(2),
            Some(3),
            None,
            Some(5),
            None,
            Some(7),
            Some(100)
        ]
    );
}

fn check_put(slots: &[Option<String>], at: usize, to: usize) {
    let mut expected = slots.to_vec();
    let mut actual = slots.to_vec();
    let valid = at < slots.len() && to < slots.len();
    if valid {
        expected.remove(at);
        expected.insert(to, Some(String::from("new")));
    }
    assert_eq!(put(&mut actual, at, to, String::from("new")), valid);
    assert_eq!(actual, expected);
}

fn check_removals(slots: &[Option<String>], at: usize, len: usize) {
    let valid = at < len && len <= slots.len();
    let mut ordered = slots.to_vec();
    let mut unordered = slots.to_vec();
    if valid {
        let suffix = ordered.split_off(len);
        ordered.remove(at);
        ordered.push(None);
        ordered.extend_from_slice(&suffix);
        unordered.truncate(len);
        unordered.swap_remove(at);
        unordered.push(None);
        unordered.extend(suffix);
    }
    let mut actual = slots.to_vec();
    assert_eq!(take(&mut actual, at, len), valid);
    assert_eq!(actual, ordered);
    let mut actual = slots.to_vec();
    assert_eq!(take_unordered(&mut actual, at, len), valid);
    assert_eq!(actual, unordered);
}
