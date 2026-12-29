use super::{Diagnostics, IpcReporter};
use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use vb_core::RunId;
use vb_ipc::server::IpcServerError;
use vb_runtime::trace::DroppedCommand;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Row = [u64; 10];
const WAIT: Duration = Duration::from_secs(5);
const ROWS: &str = include_str!("../../../../specs/tla/IpcReporterQueue.rows");

fn fixture() -> Result<Vec<Row>> {
    let mut rows = Vec::<Row>::new();
    for line in ROWS.lines() {
        let fields = line
            .split_whitespace()
            .map(str::parse)
            .collect::<std::result::Result<Vec<u64>, _>>()?;
        rows.push(fields.try_into().map_err(|_| "invalid reporter row")?);
    }
    Ok(rows)
}

#[test]
fn replay_ipc_reporter_queue() -> Result<()> {
    let rows = fixture()?;
    let traces = rows.chunk_by(|a, b| a[..3] == b[..3]);
    assert_eq!(rows.len(), 188);
    let mut count = 0;
    for trace in traces {
        replay(trace)?;
        count += 1;
    }
    assert_eq!(count, 8);
    Ok(())
}

// Hold the real writer at a startup marker. A permit advances exactly one line.
struct Sink {
    lines: mpsc::Receiver<String>,
    permits: Option<mpsc::Sender<()>>,
    expected: VecDeque<(u64, String)>,
    delivered: u64,
    last: u64,
}

impl Sink {
    fn start() -> Result<(Self, IpcReporter)> {
        let (write, lines) = mpsc::channel();
        let (permits, ready) = mpsc::channel();
        let reporter = IpcReporter(Diagnostics::start(move |line| {
            drop(write.send(line));
            let _release = ready.recv_timeout(WAIT);
        })?);
        reporter.notice("startup".into());
        assert_eq!(lines.recv_timeout(WAIT)?, "startup");
        Ok((
            Self {
                lines,
                permits: Some(permits),
                expected: VecDeque::new(),
                delivered: 0,
                last: 0,
            },
            reporter,
        ))
    }

    fn receive(&mut self) -> Result<()> {
        let (id, text) = self.expected.pop_front().ok_or("unexpected delivery")?;
        assert_eq!(self.lines.recv_timeout(WAIT)?, text);
        self.delivered += 1;
        self.last = id;
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        drop(self.permits.take());
        while !self.expected.is_empty() {
            self.receive()?;
        }
        assert_eq!(
            self.lines.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        Ok(())
    }
}

fn send(reporter: &mut IpcReporter, op: u64, step: u64, now: Instant) -> Result<String> {
    let text = format!("line {step}");
    match op {
        1 => {
            reporter.client_error(IpcServerError::TooManyClients);
            return Ok("ipc peer error: too many clients".into());
        }
        2 => {
            reporter.dropped_command(DroppedCommand {
                run: RunId::new(7),
                ticket: Some(3),
                reason: "busy".into(),
                total: 2,
            });
            return Ok("run 7: an accepted command was dropped: busy (2 since start)".into());
        }
        3 => reporter.notice(text.clone()),
        4 | 5 => reporter.0.limited(|| text.clone(), now),
        _ => return Err("unknown send".into()),
    }
    Ok(text)
}

struct Instance {
    sink: Sink,
    live: Option<IpcReporter>,
    base: Instant,
    next: u64,
}

impl Instance {
    fn start() -> Result<Self> {
        let (sink, reporter) = Sink::start()?;
        assert_eq!(reporter.0.last_report(), None);
        Ok(Self {
            sink,
            live: Some(reporter),
            base: Instant::now(),
            next: 1,
        })
    }

    fn advance(&mut self, row: Row) -> Result<()> {
        let [_, _, _, step, op, tick, last, queued, delivered, tail] = row;
        assert_eq!(step, self.next);
        self.next += 1;
        if op <= 5 {
            self.produce(step, op, tick, last, queued)?;
        } else {
            lifecycle(op, &mut self.live, &mut self.sink)?;
        }
        assert_eq!(
            (
                u64::try_from(self.sink.expected.len())?,
                self.sink.delivered,
                self.sink.last
            ),
            (queued, delivered, tail)
        );
        Ok(())
    }

    fn produce(&mut self, step: u64, op: u64, tick: u64, last: u64, queued: u64) -> Result<()> {
        let log = self.live.as_mut().ok_or("send after shutdown")?;
        let text = send(log, op, step, self.base + Duration::from_millis(tick))?;
        let stamp = log.0.last_report().ok_or("missing rate timestamp")?;
        if step == 1 {
            self.base = stamp;
        }
        assert_eq!(stamp, self.base + Duration::from_millis(last));
        if queued > u64::try_from(self.sink.expected.len())? {
            self.sink.expected.push_back((step, text));
        }
        Ok(())
    }

    fn through(&mut self, rows: &[Row], key: [u64; 3], end: u64) -> Result<()> {
        let start = self.next;
        for &row in rows
            .iter()
            .filter(|r| r[..3] == key && (start..=end).contains(&r[3]))
        {
            self.advance(row)?;
        }
        assert_eq!(self.next, end + 1);
        Ok(())
    }

    fn closed(&self) -> bool {
        self.live.is_none() && self.sink.permits.is_none()
    }
}

fn replay(trace: &[Row]) -> Result<()> {
    let mut instance = Instance::start()?;
    for &row in trace {
        instance.advance(row)?;
    }
    assert!(instance.closed());
    Ok(())
}

// Compose two independently checked TLC traces. B starts while A is full,
// sends after A drops its sender, then drains before A's blocked writer resumes.
#[test]
fn replay_ipc_reporter_isolation() -> Result<()> {
    let rows = fixture()?;
    for (first, second) in [(1, 2), (2, 1)] {
        let stalled = [first, 0, 1];
        let flowing = [second, 1, 0];
        let mut a = Instance::start()?;
        a.through(&rows, stalled, 17)?;
        let mut b = Instance::start()?;
        b.through(&rows, flowing, 4)?;
        a.through(&rows, stalled, 23)?;
        assert!(a.live.is_none() && b.live.is_some());
        b.through(&rows, flowing, 23)?;
        assert!(b.closed());
        a.through(&rows, stalled, 24)?;
        assert!(a.closed());
    }
    Ok(())
}

fn lifecycle(op: u64, live: &mut Option<IpcReporter>, sink: &mut Sink) -> Result<()> {
    match op {
        6 => {
            sink.permits.as_ref().ok_or("writer closed")?.send(())?;
            sink.receive()?;
        }
        7 => {
            let start = Instant::now();
            drop(live.take().ok_or("already closed")?);
            assert!(
                (Duration::from_millis(250)..Duration::from_secs(2)).contains(&start.elapsed()),
                "blocked shutdown must wait only for the grace interval"
            );
            assert_eq!(sink.lines.try_recv(), Err(mpsc::TryRecvError::Empty));
        }
        8 => sink.flush()?,
        9 => {
            drop(sink.permits.take());
            drop(live.take().ok_or("already closed")?);
            sink.flush()?;
        }
        _ => return Err("unknown lifecycle action".into()),
    }
    Ok(())
}
