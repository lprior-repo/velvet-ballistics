use super::*;
use std::time::{Duration, UNIX_EPOCH};
use turmoil::net::UdpSocket;

const MODEL: &str = include_str!("../fixtures/action_race.txt");
const SEED: u64 = 73;

#[derive(Clone, Copy, Debug)]
struct Edge {
    input: [u8; 4],
    before: &'static str,
    after: &'static str,
    result: &'static str,
    writes: &'static str,
    trace: &'static str,
}

fn schedule(cancel_first: bool, delay: u8) -> Result<Vec<Edge>> {
    let winner = if cancel_first { "Cancel" } else { "Complete" };
    let mut steps = Vec::new();
    for line in MODEL.lines() {
        let fields: [&str; 12] = line
            .split('|')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| line)?;
        let [
            first,
            at,
            index,
            time,
            rank,
            order,
            op,
            before,
            after,
            result,
            writes,
            trace,
        ] = fields;
        if first != winner || at.parse::<u8>()? != delay {
            continue;
        }
        compare(index.parse::<usize>()?, steps.len())?;
        let kind = match op {
            "Cancel" => b'C',
            "Complete" => b'A',
            "Tick" => b'T',
            _ => return Err(line.into()),
        };
        steps.push(Edge {
            input: [time.parse()?, rank.parse()?, order.parse()?, kind],
            before,
            after,
            result,
            writes,
            trace,
        });
    }
    compare(steps.len(), 4 + usize::from(delay.max(1)))?;
    Ok(steps)
}

struct Owner {
    runtime: Runtime,
    journal: Arc<VolatileRuntimeJournal>,
    ticket: ActionTicket,
    abi: WorkflowDigest,
    history: Vec<J>,
    retired: Option<bool>,
}

impl Owner {
    fn new() -> Result<Self> {
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let (runtime, ticket, abi) = submit(&journal, RunId::new(73))?;
        let history = journal.snapshot()?;
        Ok(Self {
            runtime,
            journal,
            ticket,
            abi,
            history,
            retired: None,
        })
    }

    fn observe(&self, state: &str) -> Result {
        let (owner, depth) = state.split_once(':').ok_or("invalid owner state")?;
        let depth = depth.parse::<usize>()?;
        let run = self.ticket.run;
        if let Some(cancelled) = self.retired {
            compare(owner, if cancelled { "Cancel" } else { "Complete" })?;
            check_retired(&self.runtime, run, cancelled, depth)?;
        } else {
            compare(owner, "Pending")?;
            let status = self.runtime.shard_status(0)?;
            compare(
                (
                    status.active_runs,
                    status.command_queue_depth,
                    status.trace_dropped,
                ),
                (1, depth, 0),
            )?;
            compare(
                self.runtime.lookup_pending_action_ticket(run, 0),
                Some(self.ticket),
            )?;
            compare(self.runtime.global_cost_usage(), 4)?;
        }
        compare(&self.journal.snapshot()?, &self.history)
    }

    fn step(&mut self, input: [u8; 4], edge: Edge) -> Result {
        compare(input, edge.input)?;
        self.observe(edge.before)?;
        let result = match input[3] {
            b'C' | b'A' => enqueue(&mut self.runtime, self.ticket, input[3] == b'C').map(|()| true),
            b'T' => self.runtime.tick_all().map_err(Into::into),
            _ => return Err("unknown delivery".into()),
        };
        match (result, edge.result) {
            (Ok(true), "Ok") => {}
            (Err(error), "NotFound")
                if error.downcast_ref::<RuntimeError>() == Some(&RuntimeError::RunNotFound) => {}
            (actual, _) => return Err(format!("{edge:?}: unexpected result {actual:?}").into()),
        }
        let trace = self.runtime.drain_trace();
        let cancelled = match (edge.writes, edge.trace) {
            ("Abandon,Cancel", "Cancel") => Some(true),
            ("Complete,Start,Succeed,Finish", "Write,Complete,Start,Finish") => Some(false),
            ("-", "-") => None,
            _ => return Err(format!("unbound effects {edge:?}").into()),
        };
        if let Some(cancelled) = cancelled {
            compare(self.retired.replace(cancelled), None)?;
            let (journal, effects) = consequences(self.ticket, cancelled, self.abi);
            self.history.extend(journal);
            compare(trace, effects)?;
        } else {
            compare(trace, vec![])?;
        }
        self.observe(edge.after)
    }
}

async fn serve(edges: std::rc::Rc<[Edge]>) -> turmoil::Result {
    let socket = UdpSocket::bind("0.0.0.0:9401").await?;
    let mut owner = Owner::new()?;
    for (index, &edge) in edges.iter().enumerate() {
        let mut packet = [0; 5];
        let (len, peer) = socket.recv_from(&mut packet).await?;
        let received = packet.get(..len).ok_or("invalid packet length")?;
        owner.step(received.try_into()?, edge)?;
        socket.send_to(&[u8::try_from(index)?], peer).await?;
    }
    Ok(())
}

async fn send(cancel_first: bool, delay: u8) -> turmoil::Result {
    let socket = UdpSocket::bind("0.0.0.0:9501").await?;
    let delay = u64::from(delay);
    let horizon = delay
        .max(1)
        .checked_add(1)
        .ok_or("delivery horizon overflow")?;
    let order = deliveries(cancel_first, delay, horizon).map_err(|e| format!("{e:?}"))?;
    for (index, row) in order.into_iter().enumerate() {
        let kind = match row.event {
            Delivery::Cancel => b'C',
            Delivery::Complete => b'A',
            Delivery::Tick => b'T',
        };
        let packet = [
            u8::try_from(row.clock.elapsed())?,
            u8::try_from(row.rank)?,
            u8::try_from(row.ordinal)?,
            kind,
        ];
        socket.send_to(&packet, ("owner", 9401)).await?;
        let mut ack = [0; 2];
        let (n, _) = socket.recv_from(&mut ack).await?;
        let received = ack.get(..n).ok_or("invalid acknowledgement length")?;
        compare(received, [u8::try_from(index)?].as_slice())?;
    }
    Ok(())
}

#[test]
fn turmoil_replays_cancel_completion_races() -> Result {
    let mut covered = 0;
    for cancel_first in [true, false] {
        for delay in [0, 1, 3] {
            let edges: std::rc::Rc<[Edge]> = schedule(cancel_first, delay)?.into();
            let mut replay = Owner::new()?;
            for &edge in edges.iter() {
                replay.step(edge.input, edge)?;
            }
            let mut sim = turmoil::Builder::new()
                .epoch(UNIX_EPOCH)
                .rng_seed(SEED)
                .min_message_latency(Duration::from_millis(1))
                .max_message_latency(Duration::from_millis(3))
                .simulation_duration(Duration::from_secs(1))
                .build();
            sim.host("owner", || serve(edges.clone()));
            sim.client("driver", send(cancel_first, delay));
            sim.run().map_err(|e| {
                format!("seed={SEED} cancel_first={cancel_first} delay={delay}: {e}")
            })?;
            covered += edges.len();
        }
    }
    compare(covered, MODEL.lines().count())
}
