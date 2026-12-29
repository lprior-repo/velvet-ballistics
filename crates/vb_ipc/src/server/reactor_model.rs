use super::*;
use crate::server::IpcServerError;

const ROWS: &str = include_str!("../../tests/fixtures/reactor_lifecycle.txt");

fn observe(
    reactor: &Reactor,
    clock: &Clock<'_>,
    offset: usize,
    effects: &str,
    reply: &str,
) -> String {
    let current = now().duration_since(clock.origin).as_millis();
    let Some(client) = reactor.server.clients.get(&1) else {
        return format!("0|0|0|0|0|0|{current}|{offset}|{effects}|{reply}");
    };
    format!(
        "1|{}|{}|{}|{}|{}|{current}|{offset}|{effects}|{reply}",
        client.read_buffer.len(),
        u8::from(client.read_ready),
        u8::from(client.write_ready),
        u8::from(!client.write_buffer.is_empty()),
        client
            .last_activity
            .duration_since(clock.origin)
            .as_millis(),
    )
}

fn fill_send_buffer(reactor: &mut Reactor) -> Check<usize> {
    let stream = reactor
        .server
        .client_stream_mut(1)
        .ok_or_else(|| TestCaseError::fail("missing accepted client"))?;
    let zeros = vec![0; 65_536];
    let mut total = 0usize;
    for _ in 0..512 {
        match stream.write(&zeros) {
            Ok(0) => return Err(TestCaseError::fail("closed during fill")),
            Ok(n) => {
                total = total
                    .checked_add(n)
                    .ok_or_else(|| TestCaseError::fail("fill overflow"))?
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock && total > 0 => return Ok(total),
            Err(e) => return Err(e.into()),
        }
    }
    Err(TestCaseError::fail(
        "send buffer did not reach backpressure",
    ))
}

fn replay(
    clock: &Clock<'_>,
    case: &str,
    ops: &[&str],
    rows: &mut std::str::Lines<'_>,
    configure_live: bool,
) -> Check {
    let mut reactor = if configure_live {
        Reactor::with_default_timeout()?
    } else {
        Reactor::new()?
    };
    let mut peer = reactor.connect(1)?;
    // Apply ReactorLifecycle's IdleLimit before the first transition. Expire and
    // DeadlineComplete distinguish idle and refreshed clients at the same tick.
    if configure_live {
        reactor.server.set_idle_timeout(Duration::from_millis(10));
    }
    let frame = IpcFrameHeader::new(IpcCommand::Health, 0, 41, 0).encode()?;
    let mut reply = "None";
    let mut effects = String::new();
    let mut filler = 0usize;
    let (prefix, rest) = frame
        .split_at_checked(2)
        .ok_or_else(|| TestCaseError::fail("missing magic"))?;
    let mut remaining = frame.as_slice();
    for (index, op) in ops.iter().copied().enumerate() {
        let before = observe(&reactor, clock, 0, &effects, reply);
        match op {
            "ClockAtDeadline" => clock.advance_to(10)?,
            "EvictAtDeadline" => reactor.server.evict_idle_clients(now()),
            "PartialInput" => {
                peer.write_all(prefix)?;
                remaining = rest;
                reactor.poll_now()?;
                reactor.partial(prefix, MagicValidationState::AwaitingMagic, now())?;
                no_reply(&mut peer)?;
            }
            "WouldBlock" => {
                reactor.turn(Some(1))?;
                if remaining.len() == rest.len() {
                    reactor.partial(prefix, MagicValidationState::AwaitingMagic, now())?;
                }
                no_reply(&mut peer)?;
            }
            "Complete" | "DeadlineComplete" => {
                peer.write_all(remaining)?;
                reactor.poll_now()?;
                healthy_once(&mut peer, 41)?;
                effects.push_str("H41");
                reply = "Healthy";
            }
            "CompleteAgain" => {
                let next = IpcFrameHeader::new(IpcCommand::Health, 0, 42, 0).encode()?;
                peer.write_all(&next)?;
                reactor.poll_now()?;
                healthy_once(&mut peer, 42)?;
                effects.push_str(",H42");
                reply = "HealthyTwice";
            }
            "QueueResponse" => {
                filler = fill_send_buffer(&mut reactor)?;
                peer.write_all(&frame)?;
                reactor.poll_now()?;
            }
            "BlockedWrite" => {
                let queued = reactor
                    .server
                    .client_write_buffer_mut(1)
                    .ok_or_else(|| TestCaseError::fail("no queued reply"))?
                    .clone();
                prop_assert!(!queued.is_empty());
                reactor.poll_now()?;
                prop_assert_eq!(
                    reactor.server.clients.get(&1).map(|c| &c.write_buffer),
                    Some(&queued)
                );
            }
            "Drain" => {
                let mut scratch = vec![0; 65_536];
                while filler != 0 {
                    let count = filler.min(scratch.len());
                    let bytes = scratch
                        .get_mut(..count)
                        .ok_or_else(|| TestCaseError::fail("drain size"))?;
                    peer.read_exact(bytes)?;
                    prop_assert!(bytes.iter().all(|b| *b == 0));
                    filler = filler
                        .checked_sub(count)
                        .ok_or_else(|| TestCaseError::fail("drain underflow"))?;
                }
                reactor.poll_now()?;
                healthy_once(&mut peer, 41)?;
                effects.push_str("H41");
                reply = "Healthy";
            }
            "PeerClose" => {
                peer.shutdown(std::net::Shutdown::Both)?;
                reactor.poll_now()?;
                prop_assert_eq!(peer.read(&mut [0; 1])?, 0);
            }
            "InvalidMagic" => {
                peer.write_all(&0xDEAD_BEEFu32.to_le_bytes())?;
                reactor.poll_now()?;
                prop_assert_eq!(peer.read(&mut [0; 1])?, 0);
            }
            "Expire" => {
                reactor.poll_now()?;
                prop_assert!(
                    !reactor.server.clients.contains_key(&1),
                    "idle client survived the deadline"
                );
                prop_assert_eq!(peer.read(&mut [0; 1])?, 0);
            }
            _ => return Err(TestCaseError::fail(format!("unmodeled operation {op}"))),
        }
        let after = observe(&reactor, clock, 0, &effects, reply);
        let actual = format!("{case}|{}|{op}|{before}|{after}", index.saturating_add(1));
        prop_assert_eq!(rows.next(), Some(actual.as_str()), "{}: {}", case, op);
    }
    if case == "ordered" {
        prop_assert_eq!(effects.as_str(), "H41,H42");
    }
    Ok(())
}

struct ScriptedWriter {
    steps: std::collections::VecDeque<std::io::Result<usize>>,
    accepted: Vec<u8>,
}

impl std::io::Write for ScriptedWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let count = self.steps.pop_front().ok_or_else(|| {
            std::io::Error::other("unexpected write after replay script was exhausted")
        })??;
        self.accepted.extend_from_slice(
            bytes
                .get(..count)
                .ok_or_else(|| std::io::Error::other("scripted write exceeds offered bytes"))?,
        );
        Ok(count)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::other("unexpected flush"))
    }
}

fn offset_state(
    reactor: &Reactor,
    clock: &Clock<'_>,
    accepted: &[u8],
    reply: &str,
) -> Check<String> {
    let pending = reactor
        .server
        .clients
        .get(&1)
        .ok_or_else(|| TestCaseError::fail("lost writer"))?
        .write_buffer
        .as_slice();
    let offset = accepted.len();
    if !pending.is_empty() || !accepted.is_empty() {
        prop_assert_eq!(b"abcdefghi".get(offset..), Some(pending));
    }
    let effects =
        std::str::from_utf8(accepted).map_err(|error| TestCaseError::fail(error.to_string()))?;
    Ok(observe(reactor, clock, offset, effects, reply))
}

fn replay_write_offsets(clock: &Clock<'_>, rows: &mut std::str::Lines<'_>) -> Check {
    use crate::server::connection_io::{writable_step, write_pending_bytes};
    use std::io::{Error, ErrorKind};
    use std::ops::ControlFlow;

    let mut writer = ScriptedWriter {
        steps: [
            Err(Error::from(ErrorKind::WouldBlock)),
            Ok(2),
            Err(Error::from(ErrorKind::Interrupted)),
            Err(Error::from(ErrorKind::WouldBlock)),
            Ok(3),
            Ok(4),
        ]
        .into(),
        accepted: Vec::new(),
    };
    let mut reactor = Reactor::new()?;
    let _peer = reactor.connect(1)?;
    let mut reply = "None";
    for (index, op) in [
        "QueueOffsetBuffer",
        "BlockedWrite",
        "ReadyToWrite",
        "PartialWrite",
        "InterruptedWrite",
        "RetryWouldBlock",
        "ReadyToWrite",
        "ResumeWrite",
        "FinishWrite",
        "FinishResponse",
    ]
    .into_iter()
    .enumerate()
    {
        let before = offset_state(&reactor, clock, &writer.accepted, reply)?;
        let client = reactor
            .server
            .clients
            .get_mut(&1)
            .ok_or_else(|| TestCaseError::fail("missing writer"))?;
        match op {
            "QueueOffsetBuffer" => {
                client.write_buffer.extend_from_slice(b"abcdefghi");
                client.write_ready = true;
            }
            "ReadyToWrite" => client.write_ready = true,
            "BlockedWrite" | "PartialWrite" | "InterruptedWrite" | "RetryWouldBlock"
            | "ResumeWrite" | "FinishWrite" | "FinishResponse" => {
                clock.advance_to(
                    u64::try_from(index.saturating_add(1))
                        .map_err(|_| TestCaseError::fail("clock overflow"))?,
                )?;
                let disposition =
                    writable_step(client, reactor.server.poll.registry(), 1, |client| {
                        write_pending_bytes(
                            &mut writer,
                            &mut client.write_buffer,
                            &mut client.write_ready,
                        )
                    })?;
                let expected = match op {
                    "BlockedWrite" | "RetryWouldBlock" | "FinishResponse" => {
                        ControlFlow::Break(false)
                    }
                    _ => ControlFlow::Continue(()),
                };
                prop_assert_eq!(disposition, expected);
                if op == "FinishWrite" {
                    prop_assert!(client.write_buffer.is_empty());
                    prop_assert_eq!(writer.accepted.as_slice(), b"abcdefghi");
                    reply = "Written";
                }
            }
            _ => {
                return Err(TestCaseError::fail(format!(
                    "unmodeled write operation {op}"
                )));
            }
        }
        let after = offset_state(&reactor, clock, &writer.accepted, reply)?;
        let actual = format!(
            "writeoffset|{:02}|{op}|{before}|{after}",
            index.saturating_add(1)
        );
        prop_assert_eq!(rows.next(), Some(actual.as_str()), "write offset: {}", op);
    }
    prop_assert_eq!(writer.steps.len(), 0);
    Ok(())
}

#[test]
fn listener_model_replays_real_accept_state_transitions() -> Check {
    let rows = include_str!("../../tests/fixtures/listener_accept.txt");
    let path = crate::tests::temp_socket_path("listener_replay");
    let mut server =
        IpcServer::bind(&path).map_err(|error| TestCaseError::fail(error.to_string()))?;
    for row in rows.lines() {
        let [outcome, last, expected] = row
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| TestCaseError::fail(format!("malformed listener row: {row}")))?;
        let last = last == "1";
        let accepted = if outcome == "Accepted" {
            let _peer = std::os::unix::net::UnixStream::connect(&path)
                .map_err(|error| TestCaseError::fail(error.to_string()))?;
            let (stream, _) = server
                .listener
                .accept()
                .map_err(|error| TestCaseError::fail(error.to_string()))?;
            Ok(mio::net::UnixStream::from_std(stream))
        } else {
            let error = match outcome {
                "WouldBlock" => std::io::Error::from(ErrorKind::WouldBlock),
                "Interrupted" => std::io::Error::from(ErrorKind::Interrupted),
                "Failed" => std::io::Error::from(ErrorKind::ConnectionReset),
                "Broken" => std::io::Error::from(ErrorKind::InvalidInput),
                other => return Err(TestCaseError::fail(format!("unexpected outcome {other}"))),
            };
            Err(error)
        };
        let stepped = server.accept_step(accepted, last, 1);
        if expected == "Stop" {
            prop_assert!(
                matches!(stepped, Err(IpcServerError::AcceptFailed { .. })),
                "{row}"
            );
            continue;
        }
        let continue_accepting = stepped.map_err(|error| TestCaseError::fail(error.to_string()))?;
        let actual = match expected {
            "Continue" => true,
            "Listen" | "Later" | "Soon" => false,
            other => return Err(TestCaseError::fail(format!("unexpected step {other}"))),
        };
        prop_assert_eq!(continue_accepting, actual, "{}", row);
        prop_assert_eq!(server.accept_deferred, expected == "Later", "{}", row);
        prop_assert_eq!(server.accept_ready, expected == "Soon", "{}", row);
    }
    std::fs::remove_file(path).map_err(|error| TestCaseError::fail(error.to_string()))?;
    Ok(())
}

#[test]
fn reactor_model_replays_tlc_io() -> Check {
    let mut rows = ROWS.lines();
    for (case, ops) in [
        ("badmagic", &["InvalidMagic"][..]),
        ("complete", &["Complete"][..]),
        (
            "deadline",
            &["ClockAtDeadline", "DeadlineComplete", "EvictAtDeadline"],
        ),
        ("drain", &["QueueResponse", "BlockedWrite", "Drain"]),
        ("expired", &["ClockAtDeadline", "Expire"]),
        ("ordered", &["Complete", "CompleteAgain"]),
        ("partial", &["PartialInput", "WouldBlock", "Complete"]),
        ("peerclose", &["PeerClose"]),
        ("wouldblock", &["WouldBlock"]),
    ] {
        if ops.contains(&"ClockAtDeadline") {
            let mut live_rows = rows.clone();
            TEST_NOW.with(|slot| replay(&Clock::start(slot), case, ops, &mut live_rows, true))?;
        }
        TEST_NOW.with(|slot| replay(&Clock::start(slot), case, ops, &mut rows, false))?;
    }
    TEST_NOW.with(|slot| replay_write_offsets(&Clock::start(slot), &mut rows))?;
    prop_assert_eq!(rows.next(), None);
    Ok(())
}

#[test]
fn vb180_shutdown_poll_replays_tlc_actions() -> Check {
    let mut rows = include_str!("../../tests/fixtures/shutdown_poll.txt").lines();
    for ending in ["Deadline", "Disconnect", "Drain"] {
        TEST_NOW.with(|slot| {
            let clock = Clock::start(slot);
            let mut reactor = Reactor::new()?;
            let mut peer = reactor.connect(1)?;
            let bystander = reactor.connect(2)?;
            let filled = fill_send_buffer(&mut reactor)?;
            let request = IpcFrameHeader::new(IpcCommand::Shutdown, 0, 82, 0);
            peer.write_all(&request.encode()?)?;
            drop(bystander);
            for phase in 1..=4 {
                if phase == 4 {
                    match ending {
                        "Deadline" => clock.advance_to(10)?,
                        "Disconnect" => peer.shutdown(std::net::Shutdown::Both)?,
                        "Drain" => discard_filler(&mut peer, filled)?,
                        _ => return Err(TestCaseError::fail("ending")),
                    }
                }
                let alive = reactor
                    .server
                    .poll_once(&mut reactor.runtime, Some(Duration::ZERO))?;
                prop_assert!(reactor.server.shutdown_acknowledged());
                let mut delivered = false;
                if phase == 4 && ending != "Disconnect" {
                    if ending == "Deadline" {
                        discard_filler(&mut peer, filled)?;
                    }
                    let mut wire = Vec::new();
                    peer.read_to_end(&mut wire)?;
                    if !wire.is_empty() {
                        let mut bytes = wire.as_slice();
                        let header = read_frame_header(&mut bytes)?;
                        prop_assert_eq!(
                            (header.command, header.correlation),
                            (IpcCommand::Shutdown, 82)
                        );
                        let body = read_frame_payload(&mut bytes, &header)?;
                        prop_assert_eq!(
                            postcard::from_bytes::<IpcResponse>(&body)?,
                            IpcResponse::ShuttingDown
                        );
                        prop_assert!(bytes.is_empty());
                        delivered = true;
                    }
                }
                let actual = format!(
                    "{ending}|{phase}|{}|{}|{}|{}|{}",
                    reactor.server.client_count(),
                    u8::from(reactor.server.has_pending_responses()),
                    u8::from(reactor.server.has_ready_work()),
                    u8::from(alive),
                    u8::from(delivered)
                );
                prop_assert_eq!(rows.next(), Some(actual.as_str()));
            }
            Ok(())
        })?;
    }
    prop_assert_eq!(rows.next(), None);
    Ok(())
}

fn discard_filler(peer: &mut UnixStream, filled: usize) -> Check {
    let mut filler = vec![0; filled];
    peer.read_exact(&mut filler)?;
    prop_assert!(filler.iter().all(|byte| *byte == 0));
    Ok(())
}
