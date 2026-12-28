#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Where the next connection in line goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Room {
    Free,
    /// The table is full. The connection idle longest gives up its place.
    Displace,
    /// Everybody held came in this turn and was not heard yet.
    Wait,
}

/// `fresh` of the `held` connections were taken in this turn.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Room::Free) == (held < places),
    (out == Room::Displace) == (held >= places && fresh < held),
    (out == Room::Wait) == (held >= places && fresh >= held),
))]
pub(super) const fn room(held: usize, fresh: usize, places: usize) -> Room {
    if held < places {
        Room::Free
    } else if fresh < held {
        Room::Displace
    } else {
        Room::Wait
    }
}

/// The limit of a frame runs from its first byte. Later bytes do not extend
/// it, or one byte now and then would keep a place for ever.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (buffered == 0),
))]
#[cfg_attr(flux, flux_rs::sig(fn(buffered: usize) -> bool[buffered == 0]))]
pub(super) const fn starts_clock(buffered: usize) -> bool {
    buffered == 0
}

#[cfg(test)]
mod tests {
    use super::{Room, room, starts_clock};

    #[test]
    fn connection_decisions_match_the_tlc_rows() -> Result<(), Box<dyn std::error::Error>> {
        let mut rows = 0;
        for line in include_str!("../../tests/fixtures/connection_lifecycle.txt").lines() {
            match line.split('|').collect::<Vec<_>>()[..] {
                ["Byte", buffered, starts] => {
                    assert_eq!(starts_clock(buffered.parse()?), starts == "1", "{line}");
                }
                ["Room", held, fresh, places, expected] => {
                    let expected = match expected {
                        "Free" => Room::Free,
                        "Displace" => Room::Displace,
                        "Wait" => Room::Wait,
                        other => return Err(other.into()),
                    };
                    let actual = room(held.parse()?, fresh.parse()?, places.parse()?);
                    assert_eq!(actual, expected, "{line}");
                }
                _ => return Err(line.into()),
            }
            rows += 1;
        }
        assert_eq!(rows, 8);
        Ok(())
    }
}
