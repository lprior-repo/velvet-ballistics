#![forbid(unsafe_code)]

#[path = "../src/queue/writer/pending_room.rs"]
mod pending_room;
use pending_room::{Places, Room, charge_batch, hold, places, retire};

// Every sum and signed difference of two u64s fits exactly in i128.
fn replay([pending, record, limit]: [u64; 3]) {
    let input = [pending, record, limit];
    let sum = i128::from(pending).saturating_add(i128::from(record));
    let difference = i128::from(pending).saturating_sub(i128::from(record));
    let bytes = u64::try_from(sum).ok();
    let attempted = bytes.unwrap_or(u64::MAX);
    let expected = if sum > i128::from(limit) {
        Room::TooMany(attempted)
    } else {
        Room::Fits(attempted)
    };
    assert_eq!(hold(pending, record, limit), expected, "hold {input:?}");
    assert_eq!(
        retire(pending, record),
        u64::try_from(difference).ok(),
        "retire {input:?}"
    );
    let charged = charge_batch(Some(pending), record);
    assert_eq!(charged, bytes, "charge_batch {input:?}");
    if charged.is_none() {
        assert_eq!(charge_batch(charged, 0), None, "lost overflow {input:?}");
    }
    check_places(input, sum);
}

fn check_places(input: [u64; 3], sum: i128) {
    let [pending, _, limit] = input;
    if let [Ok(held), Ok(wanted), Ok(capacity)] = input.map(usize::try_from) {
        let expected = if pending > limit {
            Places::Broken
        } else if sum > i128::from(limit) {
            Places::Full
        } else {
            Places::Free
        };
        assert_eq!(places(held, wanted, capacity), expected, "places {input:?}");
    }
}

#[test]
fn pending_room_matches_wide_arithmetic() {
    for input in [
        [1, 1, 2],
        [3, 4, 10],
        [5, 0, 4],
        [6, 7, 10],
        [u64::MAX - 1, 1, u64::MAX],
        [u64::MAX, 1, u64::MAX],
    ] {
        replay(input);
    }
}
