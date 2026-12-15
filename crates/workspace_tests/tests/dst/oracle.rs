//! Independent predictions for the run-73 lost acknowledgement scenario.
//! Retain the client ledger across worker exits and discard each volatile queue.
#![forbid(unsafe_code)]

use std::{collections::BTreeMap, fs, path::Path};

/// Sequence number and action for run 73, step 1, attempt 1.
type Row = (u8, u8);
type Group = &'static [Row];

const HEAD: Group = &[(0, 2)];
const PAIR: Group = &[(1, 2), (2, 2)];
const CONFLICT: Group = &[(1, 2), (2, 3)];
const TAIL: Group = &[(3, 2)];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Operation {
    Open,
    Enqueue,
    Full,
    Duplicate(u8),
    Flush {
        drained: usize,
        written: usize,
        inserted: usize,
    },
    Ack(u8),
    Exit(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Snapshot {
    worker: String,
    operation: Operation,
    /// All rows accepted by this worker, including subsequent conflicts.
    accepted: Vec<Row>,
    durable: Vec<Row>,
    client: Vec<u8>,
    queue: Vec<Row>,
    journaled: usize,
    strict: usize,
    high: Option<u8>,
}

#[derive(Default)]
struct Ledger {
    durable: BTreeMap<u8, u8>,
    client: Vec<u8>,
    history: Vec<Snapshot>,
}

#[derive(Default)]
struct Queue {
    accepted: Vec<Row>,
    groups: Vec<Group>,
}

impl Queue {
    fn rows(&self) -> Vec<Row> {
        self.groups.concat()
    }

    fn enqueue(&mut self, group: Group, capacity: usize) -> Operation {
        if self.rows().len().saturating_add(group.len()) > capacity {
            return Operation::Full;
        }
        self.accepted.extend_from_slice(group);
        self.groups.push(group);
        Operation::Enqueue
    }

    fn flush(&mut self, durable: &mut BTreeMap<u8, u8>, limit: usize) -> (Operation, Vec<Row>) {
        // Select the longest fitting prefix, always taking the first group whole.
        let mut rows = Vec::new();
        let mut selected = 0usize;
        for group in &self.groups {
            if selected > 0 && rows.len().saturating_add(group.len()) > limit {
                break;
            }
            rows.extend_from_slice(group);
            selected = selected.saturating_add(1);
        }
        let conflict = rows
            .iter()
            .filter_map(|&(n, a)| {
                durable
                    .get(&n)
                    .is_some_and(|&stored| stored != a)
                    .then_some(n)
            })
            .min();
        if let Some(n) = conflict {
            return (Operation::Duplicate(n), Vec::new());
        }
        let before = durable.len();
        durable.extend(rows.iter().copied());
        self.groups.drain(..selected);
        (
            Operation::Flush {
                drained: rows.len(),
                written: rows.len(),
                inserted: durable.len().saturating_sub(before),
            },
            rows,
        )
    }
}

impl Ledger {
    fn observe(&mut self, worker: &str, operation: Operation, pending: &Queue) {
        let queue = pending.rows();
        self.history.push(Snapshot {
            worker: worker.into(),
            operation,
            accepted: pending.accepted.clone(),
            durable: self.durable.iter().map(|(&n, &a)| (n, a)).collect(),
            client: self.client.clone(),
            high: queue.iter().map(|&(n, _)| n).max(),
            journaled: queue.len(),
            strict: 0,
            queue,
        });
    }
}

fn simulate(capacity: usize, limit: usize) -> Vec<Snapshot> {
    // Inputs specify worker lifecycle and delivery, never expected ledger state.
    let all: &[Group] = &[HEAD, PAIR, TAIL];
    let mut model = Ledger::default();
    for (name, groups, flushes, delivered, code) in [
        ("before", all, 0, 0, 86),
        ("lose", all, 2, 1, 87),
        ("conflict", &[CONFLICT, TAIL], 1, 0, 0),
        ("retry", &[PAIR, TAIL], 2, 2, 0),
        ("verify", &[], 1, 0, 0),
    ] {
        let mut queue = Queue::default();
        model.observe(name, Operation::Open, &queue);
        for &group in groups {
            let outcome = queue.enqueue(group, capacity);
            model.observe(name, outcome, &queue);
        }
        for turn in 0..flushes {
            let (outcome, rows) = queue.flush(&mut model.durable, limit);
            model.observe(name, outcome, &queue);
            if turn < delivered {
                for (seq, _) in rows {
                    model.client.push(seq);
                    model.observe(name, Operation::Ack(seq), &queue);
                }
            }
        }
        model.observe(name, Operation::Exit(code), &queue);
    }
    model.history
}

fn predict() -> Vec<Snapshot> {
    simulate(4, 2)
}

// Fixed ActionFailedEvent layout. All postcard fields in this script fit one byte.
fn encode((seq, action): Row) -> Vec<u8> {
    let payload = [15, 73, seq, 1, action, 1];
    let mut record = b"EJBV".to_vec();
    record.extend(1u16.to_le_bytes());
    record.extend(15u16.to_le_bytes());
    record.extend(60u32.to_le_bytes());
    record.extend(6u32.to_le_bytes());
    record.extend(u64::from(seq).to_le_bytes());
    record.extend_from_slice(blake3::hash(&payload).as_bytes());
    record.extend(crc32c::crc32c(&record).to_le_bytes());
    record.extend(payload);
    record
}

fn reports(trace: &[Snapshot]) -> String {
    let mut text = String::new();
    for step in trace {
        if let Operation::Exit(code) = step.operation {
            text.push_str(&format!(
                "PASS {} worker={code} client={:?}\n",
                step.worker, step.client
            ));
        }
    }
    text
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{} {e}", path.display()))
}

fn children(dir: &Path, prefix: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{} {e}", dir.display()))? {
        let name = entry
            .map_err(|e| e.to_string())?
            .file_name()
            .into_string()
            .map_err(|_| "invalid entry name")?;
        if name.starts_with(prefix) {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

fn check_retained(case: &Path, trace: &[Snapshot]) -> Result<(), String> {
    if read(&case.join("results.txt"))? != reports(trace).as_bytes() {
        return Err("worker exits or client ledger mismatch".into());
    }
    let durable = &trace.last().ok_or("empty trace")?.durable;
    if children(case, "row-")?.len() != durable.len() {
        return Err("wrong retained row count".into());
    }
    for &event in durable {
        let name = format!("row-{}", event.0);
        if read(&case.join(&name))? != encode(event) {
            return Err(format!("{name} changed"));
        }
    }
    Ok(())
}

// Fixed postcard Vec<Vec<u8>> with at most four records of 66 bytes each.
fn prefix(rows: &[Row]) -> Result<Vec<u8>, String> {
    let mut bytes = vec![u8::try_from(rows.len()).map_err(|e| e.to_string())?];
    for &row in rows {
        bytes.push(66);
        bytes.extend(encode(row));
    }
    Ok(bytes)
}

// Match the probe's public queue observations at reopen, after all enqueues,
// and after each attempted flush, including the conflicting and empty ones.
fn queue_report(trace: &[Snapshot], worker: &str) -> String {
    let mut lines = String::new();
    for step in trace.iter().filter(|step| step.worker == worker) {
        let observed = match step.operation {
            Operation::Open | Operation::Flush { .. } | Operation::Duplicate(_) => true,
            Operation::Enqueue => step.accepted.ends_with(TAIL),
            _ => false,
        };
        if observed {
            lines.push_str(&format!(
                "{} {} {:?}\n",
                step.journaled, step.strict, step.high
            ));
        }
    }
    lines
}

/// Require every fresh observation. Legacy receipts omit per-worker prefixes.
pub(super) fn check_case(case: &Path) -> Result<(), String> {
    let trace = predict();
    check_retained(case, &trace)?;
    for exit in trace
        .iter()
        .filter(|s| matches!(s.operation, Operation::Exit(_)))
    {
        let worker = &exit.worker;
        if read(&case.join(format!("{worker}-rows.bin")))? != prefix(&exit.durable)? {
            return Err(format!("{worker} durable prefix mismatch"));
        }
        if read(&case.join(format!("{worker}-queue.txt")))?
            != queue_report(&trace, worker).as_bytes()
        {
            return Err(format!("{worker} queue mismatch"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_ledgers_distinguish_acceptance_commit_and_delivery() {
        let exits: Vec<_> = predict()
            .into_iter()
            .filter_map(|s| {
                matches!(s.operation, Operation::Exit(_)).then_some((
                    s.worker,
                    s.accepted.len(),
                    s.durable.len(),
                    s.client,
                    s.queue.len(),
                    s.high,
                ))
            })
            .collect();
        assert_eq!(
            exits,
            vec![
                ("before".into(), 4, 0, vec![], 4, Some(3)),
                ("lose".into(), 4, 3, vec![0], 1, Some(3)),
                ("conflict".into(), 3, 3, vec![0], 3, Some(3)),
                ("retry".into(), 3, 4, vec![0, 1, 2, 3], 0, None),
                ("verify".into(), 0, 4, vec![0, 1, 2, 3], 0, None),
            ]
        );
    }

    #[test]
    fn atomic_pair_survives_small_limit_conflict_and_duplicate_retry() {
        let ops: Vec<_> = simulate(4, 1)
            .into_iter()
            .filter_map(|s| {
                matches!(
                    s.operation,
                    Operation::Duplicate(_) | Operation::Flush { .. }
                )
                .then_some(s.operation)
            })
            .collect();
        let flush = |rows, inserted| Operation::Flush {
            drained: rows,
            written: rows,
            inserted,
        };
        assert_eq!(
            ops,
            vec![
                flush(1, 1),
                flush(2, 2),
                Operation::Duplicate(2),
                flush(2, 0),
                flush(1, 1),
                flush(0, 0)
            ]
        );
    }

    #[test]
    fn capacity_refuses_the_whole_group() {
        let mut queue = Queue::default();
        assert_eq!(queue.enqueue(HEAD, 2), Operation::Enqueue);
        assert_eq!(queue.enqueue(PAIR, 2), Operation::Full);
        assert_eq!(queue.accepted, HEAD);
        assert_eq!(queue.rows(), HEAD);
    }

    fn write_case(dir: &Path) -> Result<(), String> {
        let trace = predict();
        let write =
            |name: &str, data: &[u8]| fs::write(dir.join(name), data).map_err(|e| e.to_string());
        write("results.txt", reports(&trace).as_bytes())?;
        for exit in trace
            .iter()
            .filter(|s| matches!(s.operation, Operation::Exit(_)))
        {
            let worker = &exit.worker;
            write(&format!("{worker}-rows.bin"), &prefix(&exit.durable)?)?;
            write(
                &format!("{worker}-queue.txt"),
                queue_report(&trace, worker).as_bytes(),
            )?;
        }
        for &event in &trace.last().ok_or("empty trace")?.durable {
            write(&format!("row-{}", event.0), &encode(event))?;
        }
        check_case(dir)
    }

    fn corrupt(name: &str, bytes: &[u8]) -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        write_case(dir.path())?;
        fs::write(dir.path().join(name), bytes).map_err(|e| e.to_string())?;
        check_case(dir.path())
    }

    #[test]
    fn rejects_premature_client_delivery() {
        let observed = reports(&predict()).replace("87 client=[0]", "87 client=[0, 1, 2]");
        assert_eq!(
            corrupt("results.txt", observed.as_bytes()),
            Err("worker exits or client ledger mismatch".into())
        );
    }

    #[test]
    fn rejects_conflicting_row_with_valid_checksums() {
        assert_eq!(
            corrupt("row-2", &encode((2, 3))),
            Err("row-2 changed".into())
        );
    }

    #[test]
    fn rejects_torn_pair_at_reopen() {
        let mut rows = vec![2, 66];
        rows.extend(encode((0, 2)));
        rows.push(66);
        rows.extend(encode((1, 2)));
        assert_eq!(
            corrupt("lose-rows.bin", &rows),
            Err("lose durable prefix mismatch".into())
        );
    }

    #[test]
    fn rejects_queue_retired_after_conflict() {
        let bad = b"0 0 None\n3 0 Some(3)\n1 0 Some(3)\n";
        assert_eq!(
            corrupt("conflict-queue.txt", bad),
            Err("conflict queue mismatch".into())
        );
    }
}
