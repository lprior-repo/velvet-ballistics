#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, UNIX_EPOCH};
use tokio::time::{sleep, timeout};
use turmoil::{Result, net::UdpSocket};
#[path = "../../velvet_ballistics/tests/support/answer_authority.rs"]
mod authority;
#[path = "dst_lifecycle_network/trace.rs"]
mod trace;
use trace::{Archive, Event, Log};
use vb_core::{RunId, UtcTimestamp, errors::CoreError};
use vb_storage::{AcceptedArtifact, FjallJournal, JournalError, JournalEvent};
use velvet_ballistics::lifecycle::{AnswerValue, JournalCommand};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

const RUN: RunId = RunId::new(83);
const SEED: u64 = 83;
const DELAY: Duration = Duration::from_millis(20);

fn name(request: u8) -> Result<&'static str> {
    match request {
        b'A' => Ok("Answer"),
        b'C' => Ok("Cancel"),
        _ => Err("unexpected lifecycle request".into()),
    }
}

fn command(request: u8, artifact: &AcceptedArtifact) -> Result<JournalCommand<'_>> {
    match request {
        b'A' => Ok(JournalCommand::Answer {
            artifact,
            boundary_seq: authority::BOUNDARY,
            value: AnswerValue::I64(-42),
        }),
        b'C' => Ok(JournalCommand::Cancel),
        _ => Err("unexpected request on owner".into()),
    }
}

fn clock(at: Duration) -> Result<UtcTimestamp> {
    UtcTimestamp::from_timestamp(i64::try_from(at.as_secs())?, at.subsec_nanos())
        .ok_or_else(|| "invalid recorded time".into())
}

fn refusal(error: CoreError) -> Result<&'static str> {
    match error {
        CoreError::LifecycleDuplicateRequest { .. } => Ok("Duplicate"),
        CoreError::LifecycleStaleRequest { .. } => Ok("Stale"),
        other => Err(other.into()),
    }
}

fn effect(event: &JournalEvent) -> Result<&'static str> {
    match event {
        JournalEvent::RunAnswered { .. } => Ok("AppendRunAnswered"),
        JournalEvent::RunCancelled { .. } => Ok("AppendRunCancelled"),
        _ => Err("unexpected journal effect".into()),
    }
}

fn sent(payload: &[u8], completed: usize) -> Result {
    try_assert_eq!(completed, payload.len())?;
    Ok(())
}

async fn serve(
    journal: Rc<FjallJournal>,
    artifact: Rc<AcceptedArtifact>,
    log: Log,
    refuse_first: bool,
) -> Result {
    let socket = UdpSocket::bind("0.0.0.0:9400").await?;
    for delivery in 0..3 {
        let mut packet = [0; 2];
        let (n, peer) = socket.recv_from(&mut packet).await?;
        let [request, _] = packet;
        if n != 1 {
            return Err("invalid delivery length".into());
        }
        let now = clock(log.borrow_mut().record(Event::Receive(request)))?;
        let history = journal.lifecycle_events(RUN)?;
        let mut refused = None;
        let mut effects = vec![format!("journal.execute:{}", name(request)?)];
        let result = command(request, &artifact)?.execute(RUN, &history, now, |event| {
            let kind = effect(event).map_err(|_| JournalError::WriteLockPoisoned)?;
            effects.push(format!("journal.append:{kind}"));
            if refuse_first && delivery == 0 {
                effects.push(format!("journal.refuse:{kind}"));
                refused = Some(event.clone());
                return Err(JournalError::WriteLockPoisoned);
            }
            journal.append_strict(event)?;
            effects.push(format!("journal.commit:{kind}"));
            Ok(())
        });
        let durable = journal.lifecycle_events(RUN)?;
        if durable != history {
            effects.push("journal.durable_state.changed".into());
        }
        let outcome = match (result, refused) {
            (Err(CoreError::JournalWriteFailure { .. }), Some(event)) => {
                log.borrow_mut()
                    .record(Event::WriteRefused(Box::new(event), durable));
                "WriteFailure"
            }
            (result, None) => {
                let label = match result {
                    Ok(event) => effect(&event)?,
                    Err(error) => {
                        let decision = refusal(error)?;
                        effects.push(format!("journal.decision:{decision}"));
                        decision
                    }
                };
                log.borrow_mut().record(Event::Apply(label.into(), durable));
                label
            }
            _ => return Err("write refusal acknowledged as success".into()),
        };
        log.borrow_mut().live_effects.push(effects);
        let payload = outcome.as_bytes();
        sent(payload, socket.send_to(payload, peer).await?)?;
        log.borrow_mut().record(Event::Reply(outcome.into()));
    }
    Ok(())
}

async fn no_ack(socket: &UdpSocket, log: &Log) -> Result {
    let mut reply = [0; 32];
    if let Ok(received) = timeout(DELAY, socket.recv_from(&mut reply)).await {
        let (n, _) = received?;
        log.borrow_mut().record(Event::Ack(
            reply.get(..n).ok_or("invalid ack length")?.to_vec(),
        ));
        return Err("unexpected delivery through blocked link".into());
    }
    log.borrow_mut().record(Event::Timeout);
    Ok(())
}

async fn send_request(socket: &UdpSocket, log: &Log, request: u8) -> Result {
    let payload = [request];
    sent(&payload, socket.send_to(&payload, ("owner", 9400)).await?)?;
    log.borrow_mut().record(Event::Send(request));
    Ok(())
}

async fn schedule(first: u8, second: u8, log: Log) -> Result {
    let socket = UdpSocket::bind("0.0.0.0:9500").await?;
    sleep(DELAY).await;
    turmoil::partition("caller", "owner");
    log.borrow_mut().record(Event::Partition);
    send_request(&socket, &log, second).await?;
    no_ack(&socket, &log).await?;
    turmoil::repair("caller", "owner");
    log.borrow_mut().record(Event::Repair);
    turmoil::hold("caller", "owner");
    log.borrow_mut().record(Event::Hold);
    send_request(&socket, &log, first).await?;
    no_ack(&socket, &log).await?;
    turmoil::release("caller", "owner");
    log.borrow_mut().record(Event::Release);
    turmoil::partition_oneway("owner", "caller");
    log.borrow_mut().record(Event::BlockReply);
    no_ack(&socket, &log).await?;
    turmoil::repair_oneway("owner", "caller");
    log.borrow_mut().record(Event::HealReply);
    for request in [first, second] {
        send_request(&socket, &log, request).await?;
        let mut reply = [0; 32];
        let (n, _) = timeout(DELAY, socket.recv_from(&mut reply)).await??;
        log.borrow_mut().record(Event::Ack(
            reply.get(..n).ok_or("invalid ack length")?.to_vec(),
        ));
    }
    Ok(())
}

fn simulate(
    log: &Log,
    artifact: Rc<AcceptedArtifact>,
    first: u8,
    second: u8,
    refuse_first: bool,
) -> Result {
    let dir = tempfile::tempdir()?;
    {
        let db = Rc::new(FjallJournal::open(dir.path(), None)?);
        db.append_strict_batch(&log.borrow().initial)?;
        let mut sim = turmoil::Builder::new()
            .epoch(UNIX_EPOCH)
            .rng_seed(SEED)
            .min_message_latency(Duration::from_millis(1))
            .max_message_latency(Duration::from_millis(3))
            .simulation_duration(Duration::from_secs(1))
            .build();
        sim.host("owner", || {
            serve(db.clone(), artifact.clone(), log.clone(), refuse_first)
        });
        sim.client("caller", schedule(first, second, log.clone()));
        sim.run()?;
    }
    log.borrow_mut().reopened = FjallJournal::open(dir.path(), None)?.lifecycle_events(RUN)?;
    Ok(())
}

fn campaign(first: u8, second: u8, refuse_first: bool) -> Result<Archive> {
    let artifact = Rc::new(authority::artifact()?);
    let log = Rc::new(RefCell::new(Archive::new(first, &artifact)));
    let result = simulate(&log, artifact, first, second, refuse_first);
    let mut archive = Rc::into_inner(log)
        .ok_or("owner retained network trace")?
        .into_inner();
    let result = result.and_then(|()| archive.record_steps());
    let bytes = postcard::to_allocvec(&archive)?;
    let checked = result.and_then(|()| trace::replay(&bytes));
    if checked.is_err() || std::env::var_os("VB_DST_ARTIFACT_DIR").is_some() {
        let path = trace::retain(&bytes)?;
        eprintln!("network trace: {}", path.display());
        if let Err(error) = checked {
            return Err(format!("{error}; cargo dst replay-network {}", path.display()).into());
        }
    }
    checked
}

#[test]
fn turmoil_lifecycle_replays_partition_delay_lost_ack_and_competition() -> Result {
    for (first, second) in [(b'A', b'C'), (b'C', b'A')] {
        for refuse_first in [false, true] {
            let archive = campaign(first, second, refuse_first)?;
            try_assert_eq!(archive.write_refused(), refuse_first)?;
            archive.print_network_effects()?;
        }
    }
    Ok(())
}

#[test]
fn network_archive_rejects_changed_durability_and_ack_order() -> Result {
    let mut archive = match std::env::var_os("VB_DST_NETWORK_REPLAY") {
        Some(path) => trace::read(&path)?,
        None => campaign(b'A', b'C', false)?,
    };
    archive.mutation_controls()
}

#[test]
fn network_reopen_requires_its_own_tla_action() -> Result {
    use velvet_ballistics_workspace_tests::replay_exact::{
        NETWORK_ACTION_BINDINGS, check_bindings,
    };

    let model = include_str!("../../../specs/tla/LifecycleNetwork.tla");
    check_bindings(model, NETWORK_ACTION_BINDINGS)?;
    let missing = model.replace("Reopen ==", "MissingReopen ==");
    try_assert_eq!(
        check_bindings(&missing, NETWORK_ACTION_BINDINGS),
        Err("TLA+ action is not declared: Reopen".to_owned())
    )?;
    Ok(())
}

#[test]
fn network_requires_complete_request_and_reply_sends() -> Result {
    for payload in [b"A".as_slice(), b"AppendRunCancelled"] {
        sent(payload, payload.len())?;
        ensure!(sent(payload, 0).is_err())?;
    }
    ensure!(sent(b"AppendRunCancelled", 1).is_err())?;
    Ok(())
}
