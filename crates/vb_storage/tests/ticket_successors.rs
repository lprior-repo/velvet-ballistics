#![forbid(unsafe_code)]

#[expect(
    dead_code,
    reason = "the standalone guard module also defines timing and attestation predicates"
)]
#[path = "../src/ticket_guard.rs"]
mod ticket_guard;

fn check_row(row: [u16; 4]) -> Result<(), String> {
    let [attempt, next, capacity, maximum] = row;
    let advances = next.checked_sub(attempt) == Some(1);
    let successor = advances && (next..=maximum).contains(&capacity);
    // The capacity predicate uses the first two columns as run and action attempts.
    let admitted = attempt > 0 && (1..=capacity).contains(&next);
    let actual = (
        ticket_guard::successor(attempt, next, capacity, maximum),
        ticket_guard::in_capacity(attempt, next, capacity),
    );
    if actual != (successor, admitted) {
        return Err(format!(
            "{row:?}: got {actual:?}, expected ({successor}, {admitted})"
        ));
    }
    Ok(())
}

#[test]
fn ticket_successor_and_admission_have_distinct_boundaries() -> Result<(), String> {
    const MAX: u16 = u16::MAX;
    for row in [
        [0, 1, 1, 1],
        [1, 2, MAX, 2],
        [65534, MAX, MAX, MAX],
        [65534, MAX, 65534, MAX],
        [65534, MAX, MAX, 65534],
        [MAX, 0, MAX, MAX],
        [MAX, MAX, MAX, MAX],
    ] {
        check_row(row)?;
    }
    Ok(())
}
