//! Valid v1 queries through the production socket server and client. Only the
//! first 19 bytes select state, pagination, cursor and correlation.
#![deny(clippy::indexing_slicing, clippy::arithmetic_side_effects)]
use std::{num::NonZeroUsize, time::Duration};
use vb_core::{CapabilitySet, RunId, RuntimePolicy};
use vb_ipc::client::IpcClient;
use vb_ipc::server::{IpcResponse as Reply, IpcServer};
use vb_ipc::{
    CommandOutcome, IpcCommand as Command, IpcFrameHeader, IpcPayload as Payload, SetAsideEntry,
};
use vb_runtime::{runtime::Runtime, shard::ShardConfig};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(8);

struct Session {
    client: IpcClient,
    server: IpcServer,
    runtime: Runtime,
    correlation: u64,
}

fn check_equal<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> Check {
    if actual != expected {
        return Err(format!("expected {expected:?}, got {actual:?}").into());
    }
    Ok(())
}

impl Session {
    fn query(&mut self, command: Command, payload: Payload, expected: Reply) -> Check {
        self.client
            .send_command(command, self.correlation, &payload)?;
        for _ in 0..5 {
            self.server
                .poll_once(&mut self.runtime, Some(Duration::ZERO))?;
        }
        let (header, response) = self.client.recv_query_response(command, self.correlation)?;
        let size = u32::try_from(postcard::to_allocvec(&expected)?.len())?;
        check_equal(
            header,
            IpcFrameHeader::new(command, 0, self.correlation, size),
        )?;
        check_equal(response, expected)?;
        self.correlation = self.correlation.wrapping_add(1);
        Ok(())
    }

    fn events(&mut self, cursor: u64, overflow: bool, inclusive: bool) -> Check {
        let dropped = self.runtime.trace_dropped();
        check_equal(dropped > 0, overflow)?;
        let history = self.runtime.numbered_events(RUN)?;
        let (last, _) = history.last().ok_or("no retained trace")?;
        let from_sequence = if inclusive { *last } else { cursor };
        let events: Vec<_> = history
            .iter()
            .filter(|(seq, _)| *seq >= from_sequence)
            .map(|(seq, event)| vb_ipc::IpcTraceEvent {
                sequence: *seq,
                kind: vb_ipc::server::trace::trace_event_kind(event),
            })
            .collect();
        self.query(
            Command::ListEvents,
            Payload::ListEvents {
                run_id: RUN,
                from_sequence,
            },
            Reply::Events {
                events: events.clone(),
            },
        )?;
        self.query(
            Command::ListEventsWithStats,
            Payload::ListEventsWithStats {
                run_id: RUN,
                from_sequence,
            },
            Reply::EventsWithStats { events, dropped },
        )?;
        check_equal(self.runtime.numbered_events(RUN)?, history)?;
        check_equal(self.runtime.trace_dropped(), dropped)?;
        Ok(())
    }

    fn outcomes(&mut self, ticket: u64, state: u8) -> Check {
        use vb_runtime::queries::CommandOutcome as Stored;
        let (stored, outcome) = match state & 3 {
            0 => (None, CommandOutcome::Unknown),
            1 => (Some(Stored::Queued), CommandOutcome::Queued),
            2 => (Some(Stored::Applied), CommandOutcome::Applied),
            _ => (
                Some(Stored::Dropped {
                    reason: "terminal".into(),
                }),
                CommandOutcome::Dropped {
                    reason: "terminal".into(),
                },
            ),
        };
        if let Some(stored) = stored {
            self.runtime
                .record_command_outcome(RUN, Some(ticket), stored);
        }
        self.query(
            Command::CommandOutcome,
            Payload::CommandOutcome {
                run_id: RUN,
                ticket,
            },
            Reply::CommandOutcome { outcome },
        )
    }

    fn page(&mut self, start: u8, count: u8) -> Check {
        self.runtime.set_aside_run(RunId::new(20), "policy".into());
        self.runtime
            .register_waiting_run(RunId::new(10), "capacity".into())?;
        let from_run = RunId::new(u64::from(start));
        let mut entries: Vec<_> = [(10, "capacity"), (20, "policy")]
            .into_iter()
            .map(|(run, reason)| SetAsideEntry {
                run_id: RunId::new(run),
                reason: reason.into(),
            })
            .filter(|entry| entry.run_id >= from_run)
            .collect();
        let more = entries.len() > usize::from(count);
        entries.truncate(usize::from(count));
        self.query(
            Command::ListSetAside,
            Payload::ListSetAside {
                from_run,
                limit: u32::from(count),
            },
            Reply::SetAside {
                entries,
                waiting: 1,
                total: 2,
                more,
            },
        )
    }
}

fn runtime(overflow: bool) -> Check<Runtime> {
    let config = ShardConfig {
        policy: RuntimePolicy::Relaxed,
        trace_capacity: 16,
        ..ShardConfig::default()
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)?;
    let source = b"version: velvet-ballistics/v1\nname: ipc_query\nwhen: {manual: {}}\nsteps:\n  - id: seed\n    set: {output: seed, value: '42'}\n  - id: done\n    finish: {result: '$step.seed'}\n";
    let plan = vb_compile::compile_workflow(source).map_err(|errors| format!("{errors:?}"))?;
    let first = if overflow { 1 } else { RUN.get() };
    for id in first..=RUN.get() {
        runtime.admit_compiled_submission(
            RunId::new(id),
            plan.clone(),
            &[],
            CapabilitySet::empty(),
            &[],
        )?;
        runtime.tick_all()?;
    }
    Ok(runtime)
}

fn exercise(data: &[u8]) -> Check {
    let mut input = data.iter().copied();
    let [mode, limit, start] = std::array::from_fn(|_| input.next().unwrap_or_default());
    let mut word = || u64::from_le_bytes(std::array::from_fn(|_| input.next().unwrap_or_default()));
    let cursor = word();
    let correlation = word();
    let overflow = mode & 1 != 0;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("query.sock");
    let server = IpcServer::bind(&path)?;
    let client = IpcClient::connect(&path)?;
    client.set_read_timeout(Some(Duration::from_secs(1)))?;
    client.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut session = Session {
        client,
        server,
        runtime: runtime(overflow)?,
        correlation,
    };
    session.events(cursor, overflow, mode & 8 != 0)?;
    session.page(start, limit)?;
    session.outcomes(cursor, mode >> 1)
}

pub fn fuzz_ipc_query(data: &[u8]) {
    let result = exercise(data);
    assert!(result.is_ok(), "IPC query parity: {result:?}");
}
