use super::{AttemptFailure, body::Body};
use std::collections::BTreeSet;
use std::io::{self, ErrorKind};
use std::time::{Duration, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{sleep, timeout};
use turmoil::{
    Result,
    net::{TcpListener, TcpStream},
};

macro_rules! check_condition {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err(format!($($message)+).into());
        }
    };
}

macro_rules! check_assert_eq {
    ($actual:expr, $expected:expr, $context:literal) => {
        let (actual, expected) = (&$actual, &$expected);
        check_condition!(
            actual == expected,
            "{}: {actual:?} != {expected:?}",
            format_args!($context)
        );
    };
}

const ROWS: &str = include_str!("../../tests/fixtures/http_body.txt");
const DATA: &[u8; 4] = b"a\0\xffd";
const LIMIT: usize = 3;

#[derive(Clone, Copy, Debug)]
struct Completion {
    at: Duration,
    request: usize,
    read: std::result::Result<usize, ErrorKind>,
}

fn apply(body: &mut Body, declared: Option<usize>, event: Completion) -> Result<String> {
    let used = body.bytes.len();
    check_assert_eq!(body.request()?, event.request, "{event:?}");
    let input = DATA.get(used..).ok_or("invalid prefix")?;
    let (op, count) = match event.read {
        Ok(0) => ("Eof", 0),
        Ok(n) => ("Chunk", n),
        Err(ErrorKind::TimedOut) => ("TimedOut", 0),
        Err(ErrorKind::WouldBlock) => ("WouldBlock", 0),
        Err(ErrorKind::ConnectionReset) => ("Reset", 0),
        Err(error) => return Err(io::Error::from(error).into()),
    };
    let phase = match body.complete(input, event.read.map_err(io::Error::from)) {
        Ok(true) => "Done",
        Ok(false) => "Read",
        Err(AttemptFailure::BodyLimit) => "BodyLimit",
        Err(AttemptFailure::Timeout) => "Timeout",
        Err(AttemptFailure::Transport) => "Transport",
        Err(other) => return Err(other.into()),
    };
    let next = body.bytes.len();
    check_assert_eq!(Some(body.bytes.as_slice()), DATA.get(..next), "{event:?}");
    Ok(format!(
        "{}|{used}|{}|{op}|{count}|{phase}|{next}",
        declared.unwrap_or(LIMIT + 1),
        event.request
    ))
}

struct Reads<'a> {
    remaining: &'a [Completion],
    offset: usize,
    requests: Vec<usize>,
}

impl io::Read for Reads<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.requests.push(buffer.len());
        let Some((event, rest)) = self.remaining.split_first() else {
            return Err(io::Error::other("read after terminal completion"));
        };
        self.remaining = rest;
        let n = event.read.map_err(io::Error::from)?;
        let end = self.offset.checked_add(n).ok_or(ErrorKind::InvalidInput)?;
        let data = DATA.get(self.offset..end).ok_or(ErrorKind::InvalidInput)?;
        buffer
            .get_mut(..n)
            .ok_or(ErrorKind::InvalidInput)?
            .copy_from_slice(data);
        self.offset = end;
        Ok(n)
    }
}

fn replay_reader(declared: Option<usize>, used: usize, event: Completion, row: &str) -> Result {
    let mut fields = row.rsplit('|');
    let next = fields
        .next()
        .ok_or("missing body length")?
        .parse::<usize>()?;
    let phase = fields.next().ok_or("missing body outcome")?;
    let prefix = Completion {
        at: Duration::ZERO,
        request: LIMIT + 1,
        read: Ok(used),
    };
    let eof = Completion {
        at: Duration::ZERO,
        request: (LIMIT + 1).checked_sub(next).ok_or("invalid next length")?,
        read: Ok(0),
    };
    let tape = [prefix, event, eof];
    let start = usize::from(used == 0);
    let (stop, terminal) = if phase == "Read" {
        let key = format!(
            "{}|{next}|{}|Eof|0|",
            declared.unwrap_or(LIMIT + 1),
            eof.request
        );
        let outcome = ROWS
            .lines()
            .find_map(|line| line.strip_prefix(&key))
            .and_then(|tail| tail.split_once('|'))
            .ok_or("missing TLC EOF successor")?
            .0;
        (3, outcome)
    } else {
        (2, phase)
    };
    let remaining = tape.get(start..stop).ok_or("invalid HTTP read trace")?;
    let mut reads = Reads {
        remaining,
        offset: 0,
        requests: Vec::new(),
    };
    let result = super::body::read_body(&mut reads, LIMIT, declared);
    check_condition!(
        reads.remaining.is_empty(),
        "HTTP adapter skipped a read: {row}"
    );
    // Check outside Read: an adapter mismatch must not look like a modeled transport error.
    let expected_requests: Vec<_> = remaining.iter().map(|event| event.request).collect();
    check_assert_eq!(reads.requests, expected_requests, "HTTP read trace: {row}");
    let expected = match terminal {
        "Done" => Ok(DATA.get(..next).ok_or("invalid final body")?),
        "BodyLimit" => Err(AttemptFailure::BodyLimit),
        "Timeout" => Err(AttemptFailure::Timeout),
        "Transport" => Err(AttemptFailure::Transport),
        _ => return Err(format!("invalid terminal outcome: {terminal}").into()),
    };
    check_assert_eq!(result.as_deref().map_err(|error| *error), expected, "{row}");
    Ok(())
}

#[test]
fn http_body_replays_tlc_completions() -> Result {
    let mut actual = BTreeSet::new();
    for declared in [None, Some(0), Some(1), Some(2), Some(3)] {
        for used in 0..=LIMIT {
            let request = (LIMIT + 1).checked_sub(used).ok_or("invalid prefix")?;
            for read in (0..=request).map(Ok).chain([
                Err(ErrorKind::TimedOut),
                Err(ErrorKind::WouldBlock),
                Err(ErrorKind::ConnectionReset),
            ]) {
                let mut body = Body::new(LIMIT, declared)?;
                if used != 0 {
                    let prefix = Completion {
                        at: Duration::ZERO,
                        request: LIMIT + 1,
                        read: Ok(used),
                    };
                    let row = apply(&mut body, declared, prefix)?;
                    check_condition!(ROWS.lines().any(|expected| expected == row), "{row}");
                    check_assert_eq!(body.bytes.len(), used, "{row}");
                }
                let event = Completion {
                    at: Duration::ZERO,
                    request,
                    read,
                };
                let row = apply(&mut body, declared, event)?;
                replay_reader(declared, used, event, &row)?;
                actual.insert(row);
            }
        }
    }
    check_condition!(
        actual.iter().map(String::as_str).eq(ROWS.lines()),
        "{actual:#?}"
    );
    for end in [End::Close, End::Extra, End::Stall] {
        simulate(end)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum End {
    Close,
    Extra,
    Stall,
}

async fn serve(end: End) -> Result {
    let listener = TcpListener::bind("0.0.0.0:8900").await?;
    let (mut stream, _) = listener.accept().await?;
    let (prefix, extra) = DATA.split_at(LIMIT);
    stream.write_all(prefix).await?;
    sleep(Duration::from_millis(10)).await;
    match end {
        End::Close => stream.shutdown().await?,
        End::Extra => stream.write_all(extra).await?,
        End::Stall => sleep(Duration::from_millis(200)).await,
    }
    Ok(())
}

async fn consume(end: End) -> Result {
    sleep(Duration::from_millis(5)).await;
    let mut stream = TcpStream::connect(("origin", 8900)).await?;
    let mut body = Body::new(LIMIT, None)?;
    let mut trace = Vec::new();
    for _ in 0..=LIMIT {
        let request = body.request()?;
        let mut storage = [0; LIMIT + 1];
        let buffer = storage.get_mut(..request).ok_or("oversized request")?;
        let read = match timeout(Duration::from_millis(50), stream.read(buffer)).await {
            Ok(result) => result.map_err(|e| e.kind()),
            Err(_) => Err(ErrorKind::TimedOut),
        };
        let event = Completion {
            at: turmoil::elapsed(),
            request,
            read,
        };
        if let Ok(n) = read {
            let used = body.bytes.len();
            check_assert_eq!(
                buffer.get(..n),
                DATA.get(used..used.checked_add(n).ok_or("read overflow")?),
                "{trace:?} {event:?}"
            );
        }
        let result = body.complete(buffer, read.map_err(io::Error::from));
        check_assert_eq!(
            Some(body.bytes.as_slice()),
            DATA.get(..body.bytes.len()),
            "{trace:?} {event:?}"
        );
        trace.push((event, body.bytes.len()));
        if result != Ok(false) {
            check_assert_eq!(
                body.bytes.as_slice(),
                DATA.get(..LIMIT).ok_or("bad prefix")?,
                "{trace:?}"
            );
            let (expected, phase) = match end {
                End::Close => (Ok(true), "Done"),
                End::Extra => (Err(AttemptFailure::BodyLimit), "BodyLimit"),
                End::Stall => (Err(AttemptFailure::Timeout), "Timeout"),
            };
            check_assert_eq!(result, expected, "{trace:?}");
            let mut replay = Body::new(LIMIT, None)?;
            let mut last = Duration::ZERO;
            let mut events = trace.iter();
            while let Some(&(input, next)) = events.next() {
                check_condition!(input.at >= last, "nonmonotonic trace: {trace:?}");
                last = input.at;
                let row = apply(&mut replay, None, input)?;
                check_assert_eq!(replay.bytes.len(), next, "{trace:?}");
                let step = if events.len() == 0 { phase } else { "Read" };
                check_condition!(
                    ROWS.lines().any(|expected| expected == row)
                        && row.split('|').nth(5) == Some(step),
                    "{trace:?}: {row}"
                );
            }
            check_assert_eq!(body.bytes, replay.bytes, "{trace:?}");
            return Ok(());
        }
    }
    Err(format!("missing terminal completion: {trace:?}").into())
}

fn simulate(end: End) -> Result {
    let mut sim = turmoil::Builder::new()
        .epoch(UNIX_EPOCH)
        .rng_seed(17)
        .min_message_latency(Duration::from_millis(1))
        .max_message_latency(Duration::from_millis(3))
        .simulation_duration(Duration::from_secs(1))
        .build();
    sim.host("origin", move || serve(end));
    sim.client("reader", consume(end));
    sim.run()
}
