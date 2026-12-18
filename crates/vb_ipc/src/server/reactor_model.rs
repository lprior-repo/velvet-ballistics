use super::*;

const ROWS: &str = include_str!("../../tests/fixtures/reactor_lifecycle.txt");

fn observe(reactor: &Reactor, clock: &Clock<'_>, reply: &str) -> String {
    let current = now().duration_since(clock.origin).as_millis();
    let Some(client) = reactor.server.clients.get(&1) else {
        return format!("0|0|0|0|0|0|{current}|{reply}");
    };
    format!(
        "1|{}|{}|{}|{}|{}|{current}|{reply}",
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
    let mut total = 0usize;
    for _ in 0..512 {
        match stream.write(&[0; 65_536]) {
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

fn replay(clock: &Clock<'_>, case: &str, ops: &[&str], rows: &mut std::str::Lines<'_>) -> Check {
    let mut reactor = Reactor::new()?;
    let mut peer = reactor.connect(1)?;
    let frame = IpcFrameHeader::new(IpcCommand::Health, 0, 41, 0).encode()?;
    let mut reply = "None";
    let mut filler = 0usize;
    let (prefix, rest) = frame
        .split_at_checked(2)
        .ok_or_else(|| TestCaseError::fail("missing magic"))?;
    let mut remaining = frame.as_slice();
    for (index, op) in ops.iter().copied().enumerate() {
        let before = observe(&reactor, clock, reply);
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
                reply = "Healthy";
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
                let mut scratch = [0; 65_536];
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
                reply = "Healthy";
            }
            "PeerClose" => {
                peer.shutdown(std::net::Shutdown::Both)?;
                reactor.poll_now()?;
            }
            "Expire" => {
                reactor.poll_now()?;
                prop_assert_eq!(peer.read(&mut [0; 1])?, 0);
            }
            _ => return Err(TestCaseError::fail(format!("unmodeled operation {op}"))),
        }
        let after = observe(&reactor, clock, reply);
        let actual = format!("{case}|{}|{op}|{before}|{after}", index.saturating_add(1));
        prop_assert_eq!(rows.next(), Some(actual.as_str()), "{}: {}", case, op);
    }
    Ok(())
}

#[test]
fn reactor_model_replays_tlc_io() -> Check {
    let mut rows = ROWS.lines();
    for (case, ops) in [
        ("complete", &["Complete"][..]),
        (
            "deadline",
            &["ClockAtDeadline", "DeadlineComplete", "EvictAtDeadline"],
        ),
        ("drain", &["QueueResponse", "BlockedWrite", "Drain"]),
        ("expired", &["ClockAtDeadline", "Expire"]),
        ("partial", &["PartialInput", "WouldBlock", "Complete"]),
        ("peerclose", &["PeerClose"]),
        ("wouldblock", &["WouldBlock"]),
    ] {
        TEST_NOW.with(|slot| replay(&Clock::start(slot), case, ops, &mut rows))?;
    }
    prop_assert_eq!(rows.next(), None);
    Ok(())
}
