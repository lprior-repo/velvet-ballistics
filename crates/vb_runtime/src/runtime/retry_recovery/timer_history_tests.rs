use super::{Row, Tail, after};

fn history(rows: [Row; 8]) -> [Tail; 8] {
    let mut tail = Tail::Absent;
    rows.map(|row| {
        tail = after(tail, row);
        tail
    })
}

#[test]
fn timer_after_overrun_starts_fresh_until_checkpoint() {
    use Row::{Checkpoint, Other, Timer};
    use Tail::{Absent, Over, Rows};

    assert_eq!(
        history([Timer, Other, Other, Other, Other, Other, Timer, Checkpoint]),
        [
            Rows(0),
            Rows(1),
            Rows(2),
            Rows(3),
            Over,
            Over,
            Rows(0),
            Absent
        ],
    );
}

#[test]
fn replacement_at_three_restarts_count_without_overrun() {
    use Row::{Checkpoint, Other, Timer};
    use Tail::{Absent, Rows};

    assert_eq!(
        history([Timer, Other, Other, Other, Timer, Other, Checkpoint, Other]),
        [
            Rows(0),
            Rows(1),
            Rows(2),
            Rows(3),
            Rows(0),
            Rows(1),
            Absent,
            Absent
        ],
    );
}
