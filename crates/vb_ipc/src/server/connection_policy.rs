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
        let mut asks = 0;
        for line in include_str!("../../tests/fixtures/connection_lifecycle.txt").lines() {
            match line.split('|').collect::<Vec<_>>()[..] {
                ["Ask", place @ ("Held" | "Line"), "TRUE"] => {
                    replay_ask(place)?;
                    asks += 1;
                    continue;
                }
                ["Byte", buffered, starts] => {
                    check_assert_eq!(starts_clock(buffered.parse()?), starts == "1", "{line}");
                }
                ["Room", held, fresh, places, expected] => {
                    let expected = match expected {
                        "Free" => Room::Free,
                        "Displace" => Room::Displace,
                        "Wait" => Room::Wait,
                        other => return Err(other.into()),
                    };
                    let actual = room(held.parse()?, fresh.parse()?, places.parse()?);
                    check_assert_eq!(actual, expected, "{line}");
                }
                _ => return Err(line.into()),
            }
            rows += 1;
        }
        check_assert_eq!(rows, 8);
        check_assert_eq!(asks, 2);
        super::super::reactor::admission_replay::replay()?;
        Ok(())
    }

    fn replay_ask(place: &str) -> Result<(), Box<dyn std::error::Error>> {
        use crate::{IpcCommand, IpcPayload, client::IpcClient};
        use std::io::Read;
        use std::os::unix::net::UnixListener;

        // Each call gets its own socket: Ask permits just one pending frame.
        for request in ["health", "shutdown", "command", "raw"] {
            let path = crate::tests::temp_socket_path("ask");
            let listener = UnixListener::bind(&path)?;
            let mut client = IpcClient::connect(&path)?;
            std::fs::remove_file(path)?;
            let held = (place == "Held").then(|| listener.accept()).transpose()?;
            let correlation = 0x0102_0304_0506_0708;
            let (command, payload) = match request {
                "health" => {
                    client.health(correlation)?;
                    (IpcCommand::Health, vec![])
                }
                "shutdown" => {
                    client.shutdown(correlation)?;
                    (IpcCommand::Shutdown, vec![])
                }
                "command" => {
                    client.send_command(IpcCommand::Health, correlation, &IpcPayload::Health)?;
                    (
                        IpcCommand::Health,
                        postcard::to_allocvec(&IpcPayload::Health)?,
                    )
                }
                _ => {
                    client.send_raw(IpcCommand::Health, correlation, b"raw")?;
                    (IpcCommand::Health, b"raw".to_vec())
                }
            };
            drop(client);
            let (mut peer, _) = match held {
                Some(peer) => peer,
                None => listener.accept()?,
            };
            let mut bytes = Vec::new();
            peer.read_to_end(&mut bytes)?;
            let expected = crate::encode_frame(command, 0, correlation, &payload)?;
            let mut written = Vec::new();
            crate::write_frame(&mut written, command, 0, correlation, &payload)?;
            check_assert_eq!(written, expected, "writer {place} {request}");
            check_assert_eq!(bytes, expected, "{place} {request}");
        }
        Ok(())
    }
}
