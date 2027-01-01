//! Closed, pure Map profile. Every record contains one packed qa1 input per round.
use super::{Gate, SOURCE_BYTES};

const HEAD: &str = concat!(
    "wf name=review start=batch\n",
    "node batch kind=map uses=[] sets=[]\n",
    "  map mode=lane items=in.rows max_items="
);
const BODY: &str = concat!(
    "\n",
    "  processor start=round\n",
    "  ok succeed=res\n",
    "  err on=[*] class=invalid fail=\"InvalidBatch\" cause=\"rejected\"\n",
    "node round kind=loop uses=[] sets=[]\n",
    "  loop max="
);
const END: &str = " test=qa1_owner until=true exhausted=deny\n";

/// Host ceilings. Source code can only request smaller limits.
const ITEMS: u32 = 1_000_000;
const LANES: u32 = 10_000;
const ROUNDS: u32 = 64;
const WORK: u32 = 8_000_000;

/// A checked batch with fixed-width input records and an immutable approval predicate.
pub struct Batch {
    work: usize,
    lanes: usize,
    rounds: usize,
    gate: Gate,
}

fn positive(s: &str, limit: u32) -> Result<u32, &'static str> {
    if s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err("E_INTEGER");
    }
    let n = s.parse::<u32>().map_err(|_| "E_INTEGER")?;
    crate::lattice::check_positive(n, limit)?;
    Ok(n)
}

fn width(value: u32) -> Result<usize, &'static str> {
    usize::try_from(value).map_err(|_| "E_WIDTH")
}

/// Compile the exact review Map profile. No fallback grammar or dynamic policy names.
///
/// # Errors
/// Rejects invalid framing, unknown fields, excessive concurrency and total work.
pub fn compile_batch(source: &[u8]) -> Result<Batch, &'static str> {
    if source.len() > SOURCE_BYTES {
        return Err("E_SIZE");
    }
    let text = std::str::from_utf8(source).map_err(|_| "E_UTF8")?;
    let body = text
        .strip_prefix(HEAD)
        .and_then(|x| x.strip_suffix(END))
        .ok_or("E_FRAME")?;
    let (limits, rounds) = body.split_once(BODY).ok_or("E_BODY")?;
    let (items, lanes) = limits.split_once(" conc=").ok_or("E_MAP")?;
    let items = positive(items, ITEMS)?;
    let lanes = positive(lanes, LANES)?;
    crate::lattice::check_map(items, lanes)?;
    let rounds = positive(rounds, ROUNDS)?;
    build(items, lanes, rounds)
}
fn build(items: u32, lanes: u32, rounds: u32) -> Result<Batch, &'static str> {
    let work = items.checked_mul(rounds).ok_or("E_OVERFLOW")?;
    if work > WORK {
        return Err("E_WORK");
    }
    Ok(Batch {
        work: width(work)?,
        lanes: width(lanes)?,
        rounds: width(rounds)?,
        gate: Gate::admit(0xa800).map_err(|_| "E_POLICY")?,
    })
}

impl Batch {
    /// Maximum input bytes and predicate evaluations.
    #[must_use]
    pub const fn work(&self) -> usize {
        self.work
    }

    /// Maximum number of logically active iterations.
    #[must_use]
    pub const fn lanes(&self) -> usize {
        self.lanes
    }

    /// Validate the entire batch, including rows after an early approval.
    ///
    /// # Errors
    /// Rejects oversized, truncated and out-of-domain records.
    pub fn count(&self, input: &[u8]) -> Result<usize, &'static str> {
        if input.len() > self.work() {
            return Err("E_ITEMS");
        }
        if !input.len().is_multiple_of(self.rounds) {
            return Err("E_LENGTH");
        }
        if input.iter().any(|v| *v >= super::kernel::ROWS) {
            return Err("E_ROW");
        }
        input.len().checked_div(self.rounds).ok_or("E_LENGTH")
    }

    /// Returns predicate calls. Output is one byte per item, in input order.
    /// Zero means denied. A positive byte is the first successful round.
    ///
    /// # Errors
    /// Input and capacity errors leave output untouched. Discard output on internal faults.
    pub fn execute(&self, input: &[u8], output: &mut [u8]) -> Result<usize, &'static str> {
        let count = self.count(input)?;
        if output.len() != count {
            return Err("E_OUTPUT");
        }
        output.fill(0);
        let mut calls = 0;
        let window = self.lanes.checked_mul(self.rounds).ok_or("E_OVERFLOW")?;
        for (rows, answers) in input.chunks(window).zip(output.chunks_mut(self.lanes)) {
            for round in 0..self.rounds {
                self.advance(rows, answers, round, &mut calls)?;
            }
        }
        Ok(calls)
    }

    fn advance(
        &self,
        rows: &[u8],
        answers: &mut [u8],
        round: usize,
        calls: &mut usize,
    ) -> Result<(), &'static str> {
        for (record, answer) in rows.chunks_exact(self.rounds).zip(answers) {
            if *answer != 0 {
                continue;
            }
            if *calls >= self.work() {
                return Err("E_WORK");
            }
            *calls = calls.checked_add(1).ok_or("E_OVERFLOW")?;
            let row = *record.get(round).ok_or("E_LENGTH")?;
            if self.gate.decide(row).map_err(|_| "E_POLICY")? {
                *answer = u8::try_from(round)
                    .map_err(|_| "E_WIDTH")?
                    .checked_add(1)
                    .ok_or("E_WIDTH")?;
            }
        }
        Ok(())
    }
}
