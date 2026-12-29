//! What `ListEvents` tells a client of a server nobody drains.
use super::IpcResponse;
use super::dispatch::dispatch_command;
use crate::{IpcCommand, IpcFrameHeader, IpcPayload, IpcTraceEvent, IpcTraceEventKind};
use std::num::NonZeroUsize;
use vb_core::workflow::node;
use vb_core::*;
use vb_runtime::{runtime::Runtime, shard::ShardConfig};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HISTORY: usize = 16;

fn workflow() -> Check<CompiledWorkflow> {
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "events".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([
            node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::default(),
        accessors: Box::default(),
        constants: Box::new([ConstValue::I64(1)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new(["value".into(), "done".into()]),
        input_slots: Box::default(),
    })?)
}

struct Daemon(Runtime);

impl Daemon {
    fn new() -> Check<Self> {
        let config = ShardConfig {
            policy: vb_core::policy::RuntimePolicy::Relaxed,
            trace_capacity: HISTORY,
            ..ShardConfig::default()
        };
        Ok(Self(Runtime::new_for_tests_and_benchmarks_only(
            NonZeroUsize::MIN,
            config,
        )?))
    }

    fn finish(&mut self, run: u64) -> Check {
        let run = RunId::new(run);
        self.0
            .admit_compiled_submission(run, workflow()?, &[], CapabilitySet::empty(), &[])?;
        self.0.tick_all()?;
        Ok(())
    }

    fn events(&mut self, run: u64, from_sequence: u64) -> Check<Vec<IpcTraceEvent>> {
        let run_id = RunId::new(run);
        let payload = postcard::to_allocvec(&IpcPayload::ListEvents {
            run_id,
            from_sequence,
        })?;
        let header = IpcFrameHeader::new(IpcCommand::ListEvents, 0, 1, 0);
        match dispatch_command(&header, &payload, &mut self.0) {
            IpcResponse::Events { events } => Ok(events),
            other => Err(format!("{other:?}").into()),
        }
    }
}

#[test]
fn a_new_run_has_events_after_the_ring_filled_up() -> Check {
    let mut daemon = Daemon::new()?;
    for run in 1..=20 {
        daemon.finish(run)?;
        let events = daemon.events(run, 0)?;
        let finished = IpcTraceEventKind::RunFinished {
            run: RunId::new(run),
        };
        check_assert_eq!(
            events.last().map(|event| &event.kind),
            Some(&finished),
            "run {run}"
        );
    }
    Ok(())
}

#[test]
fn an_event_keeps_its_number_while_older_ones_leave() -> Check {
    let mut daemon = Daemon::new()?;
    daemon.finish(1)?;
    daemon.finish(2)?;
    let before = daemon.events(2, 0)?;
    daemon.finish(3)?;
    daemon.finish(4)?;
    let after = daemon.events(2, 0)?;
    check_condition!(!after.is_empty(), "history holds {HISTORY} events");
    check_condition!(before.ends_with(&after), "{before:?} then {after:?}");
    let last = after.last().ok_or("last event")?.sequence;
    check_assert_eq!(daemon.events(2, last)?.len(), 1);
    check_assert_eq!(daemon.events(2, last + 1)?, []);
    Ok(())
}

#[test]
fn socket_queries_keep_legacy_events_and_report_overflow() -> Check {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;
    let mut daemon = Daemon::new()?;
    for run in 1..=20 {
        daemon.finish(run)?;
    }
    let dropped = daemon.0.trace_dropped();
    check_condition!(dropped > 0);
    let events = daemon.events(20, 0)?;
    check_condition!(!events.is_empty());
    let path = crate::tests::temp_socket_path("query_golden");
    let mut server = super::IpcServer::bind(&path)?;
    let mut peer = UnixStream::connect(&path)?;
    peer.set_read_timeout(Some(Duration::from_secs(2)))?;
    // Old ListEvents client requests a cursor beyond the last event (16383).
    peer.write_all(&[
        84, 76, 66, 86, 1, 0, 5, 0, 0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 4, 20, 255,
        127,
    ])?;
    for _ in 0..5 {
        server.poll_once(&mut daemon.0, Some(Duration::from_millis(10)))?;
    }
    let mut reply = [0; 26];
    peer.read_exact(&mut reply)?;
    check_assert_eq!(
        reply,
        [
            84, 76, 66, 86, 1, 0, 5, 0, 0, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 4, 0
        ]
    );
    let mut client = crate::client::IpcClient { stream: peer };
    client.send_command(
        IpcCommand::ListEventsWithStats,
        43,
        &IpcPayload::ListEventsWithStats {
            run_id: RunId::new(20),
            from_sequence: 0,
        },
    )?;
    for _ in 0..5 {
        server.poll_once(&mut daemon.0, Some(Duration::from_millis(10)))?;
    }
    let (header, response) = client.recv_response(crate::MaxPayloadBytes::DEFAULT)?;
    check_assert_eq!(header.correlation, 43);
    check_assert_eq!(response, IpcResponse::EventsWithStats { events, dropped });
    Ok(())
}

#[test]
fn an_accepted_cancel_is_queryable_before_and_after_delivery() -> Check {
    use crate::payloads::CommandOutcome;
    let mut daemon = Daemon::new()?;
    let run_id = RunId::new(27);
    daemon
        .0
        .admit_compiled_submission(run_id, workflow()?, &[], CapabilitySet::empty(), &[])?;
    let cancel = IpcFrameHeader::new(IpcCommand::CancelRun, 0, u64::MAX, 2);
    check_assert_eq!(
        dispatch_command(&cancel, &[2, 27], &mut daemon.0),
        IpcResponse::AcceptedRun { run_id: 27 }
    );
    let payload = postcard::to_allocvec(&IpcPayload::CommandOutcome {
        run_id,
        ticket: u64::MAX,
    })?;
    let query = IpcFrameHeader::new(
        IpcCommand::CommandOutcome,
        0,
        2,
        u32::try_from(payload.len())?,
    );
    check_assert_eq!(
        dispatch_command(&query, &payload, &mut daemon.0),
        IpcResponse::CommandOutcome {
            outcome: CommandOutcome::Queued
        }
    );
    check_assert_eq!(
        dispatch_command(&cancel, &[2, 27], &mut daemon.0),
        IpcResponse::AcceptedRun { run_id: 27 }
    );
    daemon.0.tick_all()?;
    check_assert_eq!(
        dispatch_command(&query, &payload, &mut daemon.0),
        IpcResponse::CommandOutcome {
            outcome: CommandOutcome::Applied
        }
    );
    daemon.0.tick_all()?;
    let result = dispatch_command(&query, &payload, &mut daemon.0);
    check_condition!(
        matches!(result, IpcResponse::CommandOutcome { outcome: CommandOutcome::Dropped {ref reason} } if !reason.is_empty()),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn set_aside_total_is_not_the_waiting_queue_length() -> Check {
    let mut daemon = Daemon::new()?;
    daemon.0.set_aside_run(RunId::new(20), "policy".into());
    daemon
        .0
        .register_waiting_run(RunId::new(10), "capacity".into())?;
    let header = IpcFrameHeader::new(IpcCommand::ListSetAside, 0, 8, 3);
    let reply = dispatch_command(&header, &[16, 0, 1], &mut daemon.0);
    check_assert_eq!(
        postcard::to_allocvec(&reply)?,
        [17, 1, 10, 8, 99, 97, 112, 97, 99, 105, 116, 121, 1, 2, 1]
    );
    Ok(())
}

#[test]
fn one_runs_two_acceptances_keep_distinct_correlations() -> Check {
    use crate::payloads::CommandOutcome;
    let mut daemon = Daemon::new()?;
    let run = RunId::new(9);
    daemon
        .0
        .admit_compiled_submission(run, workflow()?, &[], CapabilitySet::empty(), &[])?;
    for ticket in [11, 12] {
        let cancel = IpcFrameHeader::new(IpcCommand::CancelRun, 0, ticket, 2);
        check_assert_eq!(
            dispatch_command(&cancel, &[2, 9], &mut daemon.0),
            IpcResponse::AcceptedRun { run_id: 9 }
        );
    }
    daemon.0.tick_all()?;
    daemon.0.tick_all()?;
    let query = IpcFrameHeader::new(IpcCommand::CommandOutcome, 0, 4, 3);
    let mut lookup = |ticket| dispatch_command(&query, &[17, 9, ticket], &mut daemon.0);
    check_assert_eq!(
        lookup(11),
        IpcResponse::CommandOutcome {
            outcome: CommandOutcome::Applied
        }
    );
    check_condition!(
        matches!(lookup(12), IpcResponse::CommandOutcome { outcome: CommandOutcome::Dropped { reason } } if !reason.is_empty())
    );
    check_assert_eq!(
        lookup(13),
        IpcResponse::CommandOutcome {
            outcome: CommandOutcome::Unknown
        }
    );
    Ok(())
}

#[test]
fn real_noop_cancel_acceptances_evict_the_oldest_ticket() -> Check {
    use crate::payloads::CommandOutcome;
    let mut daemon = Daemon::new()?;
    daemon.finish(3)?;
    for ticket in 0..=u64::try_from(vb_runtime::queries::OUTCOME_TABLE_LIMIT)? {
        let cancel = IpcFrameHeader::new(IpcCommand::CancelRun, 0, ticket, 2);
        check_assert_eq!(
            dispatch_command(&cancel, &[2, 3], &mut daemon.0),
            IpcResponse::AcceptedRun { run_id: 3 }
        );
    }
    let query = IpcFrameHeader::new(IpcCommand::CommandOutcome, 0, 4, 3);
    for (ticket, outcome) in [(0, CommandOutcome::Unknown), (1, CommandOutcome::Applied)] {
        check_assert_eq!(
            dispatch_command(&query, &[17, 3, ticket], &mut daemon.0),
            IpcResponse::CommandOutcome { outcome }
        );
    }
    Ok(())
}
