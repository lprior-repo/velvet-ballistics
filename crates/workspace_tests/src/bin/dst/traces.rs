//! Synthetic in-memory lost-acknowledgement reducer. No production storage or wire formats.
//! Group boundaries are fixed at [0], [1, 2], [3] for synthetic run 73.
//! Replay stops at the first divergence and reports the processed prefix length.

use std::collections::VecDeque;

const HEADER: &str = "trace-v1 run73-groups121 empty";
const MAX_OPS: usize = 128;
const MAX_BYTES: usize = 8192;
const PREFIX: [usize; 4] = [0, 1, 3, 4];
const GROUPS: [&[u8]; 3] = [&[0], &[1, 2], &[3]];
const ROWS: [u8; 4] = [0, 1, 2, 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Submit,
    Ack,
    Drop,
    Restart,
    SyncFail,
    Inspect,
}

pub(crate) const EXAMPLE: &[Op] = {
    use Op::*;
    &[
        Submit, Restart, Inspect, Submit, Ack, Drop, Restart, Inspect, Submit, SyncFail, Inspect,
        Ack, Ack, Restart,
    ]
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Writer {
    Correct,
    Duplicate,
    Competing,
}

/// A closed vocabulary keeps diagnostics independent of untrusted input values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Header,
    Size,
    Operation,
    Prerequisite,
    Budget,
    NoFailure,
    Unstable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Invariant {
    DurableRows,
    ClientAck,
    PendingGroups,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    ExactPrefix,
    Duplicate,
    Diverged,
    Advanced,
    Stale,
    ExactQueue,
}

/// Identity excludes the step number and mutable counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) scenario: &'static str,
    pub(crate) invariant: Invariant,
    pub(crate) operation: Op,
    pub(crate) expected: Class,
    pub(crate) actual: Class,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub(crate) failure: Option<Failure>,
    pub(crate) steps: usize,
    pub(crate) durable: usize,
    pub(crate) acknowledged: usize,
    pub(crate) pending: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reduction {
    pub(crate) ops: Vec<Op>,
    pub(crate) attempts: usize,
    pub(crate) failure: Failure,
}

fn check_size(n: usize) -> Result<(), Error> {
    if (1..=MAX_OPS).contains(&n) {
        Ok(())
    } else {
        Err(Error::Size)
    }
}

/// Parse only synthetic operation names, with one command per line.
pub(crate) fn parse(text: &str) -> Result<Vec<Op>, Error> {
    if text.len() > MAX_BYTES {
        return Err(Error::Size);
    }
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err(Error::Header);
    }
    let mut ops = Vec::new();
    for line in lines {
        if ops.len() == MAX_OPS {
            return Err(Error::Size);
        }
        ops.push(match line {
            "submit" => Op::Submit,
            "ack" => Op::Ack,
            "drop" => Op::Drop,
            "restart" => Op::Restart,
            "sync_fail" => Op::SyncFail,
            "inspect" => Op::Inspect,
            _ => return Err(Error::Operation),
        });
    }
    check_size(ops.len())?;
    Ok(ops)
}

pub(crate) fn encode(ops: &[Op]) -> Result<String, Error> {
    check_size(ops.len())?;
    let mut text = format!("{HEADER}\n");
    for op in ops {
        text.push_str(match op {
            Op::Submit => "submit\n",
            Op::Ack => "ack\n",
            Op::Drop => "drop\n",
            Op::Restart => "restart\n",
            Op::SyncFail => "sync_fail\n",
            Op::Inspect => "inspect\n",
        });
    }
    Ok(text)
}

#[derive(Default)]
struct Oracle {
    committed: usize,
    received: usize,
    queued: bool,
    lost: bool,
}

impl Oracle {
    fn advance(&mut self, op: Op) -> Result<(), Error> {
        let flushable = self.queued && !self.lost;
        match op {
            Op::Inspect => (),
            Op::Restart => {
                self.queued = false;
                self.lost = false;
            }
            Op::Submit if !self.queued && self.received < GROUPS.len() => self.queued = true,
            Op::Drop if flushable && self.received == 1 && self.committed == 1 => {
                self.committed = 2;
                self.lost = true;
            }
            Op::SyncFail if flushable && self.received < self.committed => (),
            Op::Ack if flushable => {
                self.received = self.received.checked_add(1).ok_or(Error::Size)?;
                self.committed = self.committed.max(self.received);
                self.queued = self.received < GROUPS.len();
            }
            _ => return Err(Error::Prerequisite),
        }
        Ok(())
    }

    fn compare(&self, worker: &Worker, operation: Op) -> Result<Option<Failure>, Error> {
        let mismatch = |invariant, expected, actual| {
            Ok(Some(Failure {
                scenario: HEADER,
                operation,
                invariant,
                expected,
                actual,
            }))
        };
        let length = *PREFIX.get(self.committed).ok_or(Error::Size)?;
        let expected = ROWS.get(..length).ok_or(Error::Size)?;
        if worker.rows != expected {
            let actual = if worker.rows.len() > expected.len() && worker.rows.starts_with(expected)
            {
                Class::Duplicate
            } else {
                Class::Diverged
            };
            return mismatch(Invariant::DurableRows, Class::ExactPrefix, actual);
        }
        if worker.client != *PREFIX.get(self.received).ok_or(Error::Size)? {
            return mismatch(Invariant::ClientAck, Class::Advanced, Class::Stale);
        }
        let pending_start = if self.lost {
            self.committed
        } else {
            self.received
        };
        let queue = if self.queued {
            GROUPS.get(pending_start..).ok_or(Error::Size)?
        } else {
            &[]
        };
        if !worker.pending.iter().eq(queue.iter()) {
            return mismatch(Invariant::PendingGroups, Class::ExactQueue, Class::Diverged);
        }
        Ok(None)
    }
}

#[derive(Default)]
struct Worker {
    rows: Vec<u8>,
    pending: VecDeque<&'static [u8]>,
    client: usize,
    sync_failed: bool,
}

impl Worker {
    fn apply(&mut self, op: Op, mode: Writer) -> Result<(), Error> {
        match op {
            Op::Inspect => (),
            Op::Restart => {
                self.pending.clear();
                self.sync_failed = false;
            }
            Op::Submit => {
                self.pending.extend(GROUPS.into_iter().filter(|g| {
                    g.first()
                        .is_some_and(|first| usize::from(*first) >= self.client)
                }));
            }
            Op::SyncFail => self.sync_failed = true,
            Op::Ack | Op::Drop => {
                let group = self.pending.pop_front().ok_or(Error::Prerequisite)?;
                let retry = self.rows.contains(group.first().ok_or(Error::Size)?);
                // Deliberate defects make failure identity observable during reduction.
                let duplicate =
                    mode == Writer::Duplicate || (mode == Writer::Competing && self.sync_failed);
                if !retry || duplicate {
                    self.rows.extend_from_slice(group);
                }
                let stale = mode == Writer::Competing && retry && !self.sync_failed;
                if op == Op::Ack && !stale {
                    self.client = self.client.checked_add(group.len()).ok_or(Error::Size)?;
                }
                self.sync_failed = false;
            }
        }
        Ok(())
    }
}

pub(crate) fn replay(ops: &[Op], writer: Writer) -> Result<Outcome, Error> {
    check_size(ops.len())?;
    let mut oracle = Oracle::default();
    let mut worker = Worker::default();
    let mut failure = None;
    let mut steps = 0usize;
    for &op in ops {
        oracle.advance(op)?;
        worker.apply(op, writer)?;
        steps = steps.checked_add(1).ok_or(Error::Size)?;
        failure = oracle.compare(&worker, op)?;
        if failure.is_some() {
            break;
        }
    }
    Ok(Outcome {
        failure,
        steps,
        durable: worker.rows.len(),
        acknowledged: worker.client,
        pending: worker.pending.iter().map(|group| group.len()).sum(),
    })
}

mod reduce;
pub(crate) use reduce::minimize;

#[cfg(test)]
mod tests;
