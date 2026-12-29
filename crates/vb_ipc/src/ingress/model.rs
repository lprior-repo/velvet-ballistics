use super::*;
use std::num::NonZeroUsize;

type Failure = Box<dyn std::error::Error>;

fn item(token: &str) -> Result<(RunId, WorkflowDigest, Bytes), Failure> {
    let (id, digest, body): (_, _, &'static [u8]) = match token {
        "A" => (11, 1, b"AB"),
        "B" => (22, 2, b"B"),
        "C" => (33, 3, b""),
        "X" => (44, 4, b"XXX"),
        _ => return Err(format!("invalid frame token {token}").into()),
    };
    Ok((
        RunId::new(id),
        WorkflowDigest::from_bytes([digest; 32]),
        Bytes::from_static(body),
    ))
}

fn receive(owner: &MemoryIngress, expected: &str) -> Result<(), Failure> {
    match (owner.try_recv(), expected) {
        (Ok(None), "Empty") | (Err(IpcError::Disconnected), "Disconnected") => Ok(()),
        (Ok(Some(frame)), label) => {
            let (run, digest, body) = item(label)?;
            if frame.run_id() != run
                || frame.workflow() != digest
                || frame.payload().bytes() != &body
            {
                return Err(
                    format!("FIFO metadata or payload mismatch for {label}: {frame:?}").into(),
                );
            }
            Ok(())
        }
        (got, wanted) => Err(format!("expected {wanted}, received {got:?}").into()),
    }
}

fn prefix(rows: &[&str]) -> Result<(), Failure> {
    let two = NonZeroUsize::new(2).ok_or("invalid bound")?;
    let limit = MaxPayloadBytes::new(two);
    let channel = MemoryIngress::bounded(QueueCapacity::new(two));
    let sender = channel.producer();
    let mut senders = Some((sender.clone(), sender));
    let mut owner = Some(channel);
    let mut steps = rows.iter().peekable();
    while let Some(row) = steps.next() {
        let mut fields = row.split('|');
        let [
            Some(_),
            Some(_),
            Some(op),
            Some(actor),
            Some(token),
            Some(wanted),
            Some(queue),
            Some(status),
            Some(link),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err(format!("malformed ingress transition {row}").into());
        };
        match (op, actor, token, wanted) {
            ("Submit", _, _, _) => {
                let (run, digest, body) = item(token)?;
                let result = match IngressFrame::new(run, digest, body, limit) {
                    Err(error) => Err(error),
                    Ok(frame) => match (actor, &owner, &senders) {
                        ("owner", Some(q), _) => q.try_submit(frame),
                        ("producer", _, Some((sender, _))) => sender.try_submit(frame),
                        ("clone", _, Some((_, clone))) => clone.try_submit(frame),
                        _ => return Err(format!("invalid producer at {row}").into()),
                    },
                };
                if !matches!(
                    (&result, wanted),
                    (Ok(()), "Ok")
                        | (Err(IpcError::Full), "Full")
                        | (Err(IpcError::Disconnected), "Disconnected")
                        | (
                            Err(IpcError::PayloadTooLarge {
                                actual: 3,
                                limit: 2
                            }),
                            "PayloadTooLarge"
                        )
                ) {
                    return Err(format!("unexpected submission {result:?} for {row}").into());
                }
            }
            ("Drain", "owner", "-", _) => receive(owner.as_ref().ok_or("missing owner")?, wanted)?,
            ("DropOwner", "owner", "-", "Dropped") => {
                drop(owner.take().ok_or("owner dropped twice")?)
            }
            ("DropProducers", "producer", "-", "Dropped") => {
                drop(senders.take().ok_or("producers dropped twice")?)
            }
            ("DisconnectSender", "owner", "-", "Dropped") if senders.is_none() => {
                owner.as_mut().ok_or("missing owner")?.disconnect_sender()
            }
            _ => return Err(format!("invalid ingress transition {row}").into()),
        }
        let Some(q) = &owner else {
            if (status, link, queue) != ("gone", "closed", "-") {
                return Err(format!("unexpected owner state {row}").into());
            }
            continue;
        };
        let contents = if queue == "-" { "" } else { queue };
        if status != "live" || q.len() != contents.len() || q.is_empty() != contents.is_empty() {
            return Err(format!("unexpected queue depth at {row}").into());
        }
        if steps.peek().is_none() {
            for label in contents.split("").filter(|s| !s.is_empty()) {
                receive(q, label)?;
            }
            receive(
                q,
                match link {
                    "open" => "Empty",
                    "closed" => "Disconnected",
                    _ => return Err("invalid channel status".into()),
                },
            )?;
        }
    }
    Ok(())
}

fn last_slot() -> Result<(), Failure> {
    let two = NonZeroUsize::new(2).ok_or("invalid bound")?;
    let queue = MemoryIngress::bounded(QueueCapacity::new(two));
    let frame = |label| -> Result<IngressFrame, Failure> {
        let (run, digest, body) = item(label)?;
        Ok(IngressFrame::new(
            run,
            digest,
            body,
            MaxPayloadBytes::new(two),
        )?)
    };
    queue.try_submit(frame("C")?)?;
    let first = queue.producer();
    let second = first.clone();
    let a = frame("A")?;
    let b = frame("B")?;
    let start = std::sync::Barrier::new(2);
    let (left, right) = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            start.wait();
            first.try_submit(a)
        });
        start.wait();
        let result = second.try_submit(b);
        (worker.join(), result)
    });
    let winner = match (left.map_err(|_| "ingress producer panicked")?, right) {
        (Ok(()), Err(IpcError::Full)) => "A",
        (Err(IpcError::Full), Ok(())) => "B",
        other => return Err(format!("invalid last-slot contention: {other:?}").into()),
    };
    receive(&queue, "C")?;
    receive(&queue, winner)?;
    receive(&queue, "Empty")
}

#[test]
fn memory_ingress_replays_tlc_edges() -> Result<(), Failure> {
    let mut rows = include_str!("../../tests/fixtures/memory_ingress.txt").lines();
    for (case, turns) in [
        ("Boundary", 10),
        ("CompeteAB", 6),
        ("CompeteBA", 6),
        ("DisconnectDrain", 6),
        ("LastAB", 6),
        ("LastBA", 6),
        ("OwnerDrop", 4),
    ] {
        let mut history = Vec::with_capacity(turns);
        for turn in 1..=turns {
            let row = rows.next().ok_or("missing ingress transition")?;
            if !row.starts_with(&format!("{case}|{turn:02}|")) {
                return Err(format!("unexpected ingress order: {row}").into());
            }
            history.push(row);
            prefix(&history)?;
        }
    }
    if rows.next().is_some() {
        return Err("extra ingress transition".into());
    }
    last_slot()
}
