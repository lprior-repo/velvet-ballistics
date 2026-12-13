#![forbid(unsafe_code)]

use super::KeyRange;

#[kani::proof]
fn key_range_contains_correct() {
    let range: KeyRange = kani::any();
    let key: u64 = kani::any();

    let result = range.contains(key);
    let expected = range.start() <= key && key <= range.end();

    kani::assert(
        result == expected,
        "contains must equal (start <= key && key <= end)",
    );

    kani::cover!(key == range.start(), "key at range start");
    kani::cover!(key == range.end(), "key at range end");
}

#[kani::proof]
fn key_range_intersection_correct() {
    let a: KeyRange = kani::any();
    let b: KeyRange = kani::any();

    let result = a.intersection(b);

    let expected_start = if a.start() > b.start() {
        a.start()
    } else {
        b.start()
    };
    let expected_end = if a.end() < b.end() { a.end() } else { b.end() };

    if expected_start <= expected_end {
        match result {
            Some(r) => {
                kani::assert(
                    r.start() == expected_start,
                    "intersection start must be max of inputs",
                );
                kani::assert(
                    r.end() == expected_end,
                    "intersection end must be min of inputs",
                );
            }
            None => {
                kani::assert(
                    false,
                    "intersection must exist when expected_start <= expected_end",
                );
            }
        }
    } else {
        kani::assert(
            result.is_none(),
            "intersection must be None when ranges are disjoint",
        );
    }

    kani::cover!(
        a.start() == b.start() && a.end() == b.end(),
        "identical ranges"
    );
    kani::cover!(a.end() < b.start(), "a entirely before b");
}

#[kani::proof]
fn key_range_disjoint_consistent() {
    let a: KeyRange = kani::any();
    let b: KeyRange = kani::any();

    let disjoint = a.is_disjoint(b);
    let intersection_none = a.intersection(b).is_none();

    kani::assert(
        disjoint == intersection_none,
        "is_disjoint must equal intersection().is_none()",
    );

    let overlap = a.start() <= b.end() && b.start() <= a.end();
    if overlap {
        kani::assert(!disjoint, "overlapping ranges must not be disjoint");
    }

    kani::cover!(a.end() < b.start(), "disjoint: a before b");
    kani::cover!(overlap, "overlapping ranges covered");
}

#[kani::proof]
fn key_range_adjacent_correctness() {
    let a: KeyRange = kani::any();
    let b: KeyRange = kani::any();

    let result = a.is_adjacent_to(b);

    let expected =
        a.end().checked_add(1) == Some(b.start()) || b.end().checked_add(1) == Some(a.start());

    kani::assert(
        result == expected,
        "is_adjacent_to must match mathematical definition",
    );

    kani::assert(
        a.is_adjacent_to(b) == b.is_adjacent_to(a),
        "is_adjacent_to must be symmetric",
    );

    if a.intersection(b).is_some() {
        kani::assert(!result, "overlapping ranges must not be adjacent");
    }

    kani::cover!(
        a.end().checked_add(1) == Some(b.start()),
        "a adjacent before b"
    );
    kani::cover!(
        b.end().checked_add(1) == Some(a.start()),
        "b adjacent before a"
    );
}
