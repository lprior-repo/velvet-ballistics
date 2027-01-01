//! Process death around a durable queue commit. Only the child arms a cut.
//! The parent retries the entire input because the last acknowledgement may be lost.
use super::{FjallJournal, JournalEvent, JournalWriterQueue, StorageLimits};
use crate::EventSeq;
use std::{cell::Cell, process::Command};
use vb_core::{ActionId, RunId, StepIdx};

type TestResult = Result<(), Box<dyn std::error::Error>>;
mod projections;
mod torn_tail;
const CHILD: &str = "queue::writer::crash_dst::child_flush";
const BEFORE: i32 = 86;
const COMMITTED: i32 = 87;
const ACKED: i32 = 88;
const GROUPS: [(usize, usize); 3] = [(0, 1), (1, 3), (3, 4)];
// Both limits yield one group per flush. At one the pair is oversized,
// at two it must be deferred behind the first row and then fit exactly.
const LIMITS: [usize; 2] = [1, 2];

// A concurrent spawn can inherit a journal lock until exec. Serialize all parent
// drivers through the final reopen, including the single-crash tests.
static CRASH_MATRIX: std::sync::Mutex<()> = std::sync::Mutex::new(());

thread_local! {
    static CUT: Cell<Option<i32>> = const { Cell::new(None) };
}

fn exit_at(phase: i32) {
    if CUT.get() == Some(phase) {
        // Skip Rust destructors, especially the Fjall handles and queue.
        std::process::exit(phase);
    }
}

pub(super) fn before_commit() {
    exit_at(BEFORE);
}

pub(super) fn after_commit() {
    exit_at(COMMITTED);
}

fn event(seq: u64) -> JournalEvent {
    JournalEvent::ActionFailedEvent {
        run: RunId::new(73),
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        action: ActionId::new(2),
        attempt: 1,
    }
}

fn workload(limit: usize) -> Result<JournalWriterQueue, crate::JournalError> {
    let queue = JournalWriterQueue::new(4, limit, StorageLimits::DEFAULT)?;
    queue.enqueue_journaled(event(0))?;
    queue.enqueue_journaled_batch(vec![event(1), event(2)])?;
    queue.enqueue_journaled(event(3))?;
    Ok(queue)
}

fn check_pending(queue: &JournalWriterQueue, retired: usize) -> TestResult {
    let count = 4_usize.checked_sub(retired).ok_or("retired beyond input")?;
    let mut bytes = 0_u64;
    for seq in retired..4 {
        let payload = postcard::experimental::serialized_size(&event(u64::try_from(seq)?))?;
        bytes = bytes
            .checked_add(u64::try_from(payload)?)
            .and_then(|n| n.checked_add(u64::from(crate::constants::RECORD_HEADER_LEN)))
            .ok_or("reservation overflow")?;
    }
    let profiles = queue.pending_profile_counts()?;
    let state = queue.state.lock().map_err(|_| "queue lock poisoned")?;
    if profiles.strict != 0
        || profiles.journaled != count
        || state.pending.len() != count
        || state.pending_bytes != bytes
    {
        return Err(format!(
            "retired={retired} expected {count} pending rows and {bytes} bytes, got {profiles:?}, {} rows and {} bytes",
            state.pending.len(), state.pending_bytes
        ).into());
    }
    Ok(())
}

fn flush_legacy_duplicate(journal: &FjallJournal) -> TestResult {
    // Reproduce the old writer's visible, process-local WAL batch.
    let mut batch = journal.database.batch();
    super::stage::stage_queued_event(
        &mut batch,
        journal,
        &event(0),
        &mut std::collections::HashSet::new(),
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    batch.durability(None).commit()?;
    let report = workload(1)?.flush_batch(journal)?;
    check_assert_eq!((report.written, report.drained), (1, 1));
    Ok(())
}

#[test]
#[ignore = "subprocess entry point for durable_prefix_recovers_at_every_boundary"]
fn child_flush() -> TestResult {
    // Running all ignored tests must never arm a crash in the main harness.
    if !std::path::Path::new(".vb-crash-child").is_file() {
        return Ok(());
    }
    let target = std::env::var("VB_CRASH_GROUP")?.parse::<usize>()?;
    let phase = std::env::var("VB_CRASH_PHASE")?.parse::<i32>()?;
    let journal = FjallJournal::open(std::path::Path::new("journal"), None)?;
    if phase == torn_tail::IDEMPOTENT {
        flush_legacy_duplicate(&journal)?;
        std::process::exit(phase);
    }
    if phase == torn_tail::BUFFERED {
        return torn_tail::write_fixture(&journal, &workload(1)?);
    }
    let limit = std::env::var("VB_CRASH_LIMIT")?.parse::<usize>()?;
    let queue = workload(limit)?;
    check_pending(&queue, 0)?;
    for (index, (start, end)) in GROUPS.into_iter().enumerate() {
        if index == target {
            CUT.set(Some(phase));
        }
        let report = queue.flush_batch_durable(&journal)?;
        let count = end.saturating_sub(start);
        if (report.drained, report.written) != (count, count) {
            return Err(format!("wrong retirement at group {index}: {report:?}").into());
        }
        check_pending(&queue, end)?;
        exit_at(ACKED);
    }
    Err("child never reached the requested boundary".into())
}

#[derive(Clone, Copy, Debug)]
struct Cut {
    index: usize,
    phase: i32,
    prefix: usize,
}

fn cuts() -> impl Iterator<Item = Cut> {
    GROUPS
        .into_iter()
        .enumerate()
        .flat_map(|(index, (start, end))| {
            [BEFORE, COMMITTED, ACKED].map(|phase| Cut {
                index,
                phase,
                prefix: if phase == BEFORE { start } else { end },
            })
        })
}

fn crash(dir: &std::path::Path, cut: Cut, limit: usize) -> TestResult {
    use std::time::Duration;
    let marker = dir.join(".vb-crash-child");
    std::fs::File::create_new(&marker)?;
    // Cargo can replace a running test binary during another build. On Linux
    // execute this exact inode so all crash children use the same build.
    #[cfg(target_os = "linux")]
    let executable = std::path::Path::new("/proc/self/exe");
    #[cfg(not(target_os = "linux"))]
    let executable = std::env::current_exe()?;
    let mut child = Command::new(executable)
        .current_dir(dir)
        .args(["--exact", CHILD, "--ignored", "--nocapture"])
        .env("VB_CRASH_GROUP", cut.index.to_string())
        .env("VB_CRASH_LIMIT", limit.to_string())
        .env("VB_CRASH_PHASE", cut.phase.to_string())
        .stdout(std::process::Stdio::null())
        .spawn()
        .map_err(|err| format!("launch crash child {cut:?}: {err}"))?;
    // Wall time only bounds a stuck child. It never determines a crash point.
    for _ in 0..3000 {
        match child.try_wait() {
            Ok(Some(status)) if status.code() == Some(cut.phase) => {
                std::fs::remove_file(marker)?;
                return Ok(());
            }
            Ok(Some(status)) => {
                return Err(format!("unexpected child status {status} at {cut:?}").into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(error) => {
                let _cleanup = child.kill();
                child.wait()?;
                return Err(error.into());
            }
        }
    }
    child.kill()?;
    child.wait()?;
    Err(format!("child timed out at {cut:?}").into())
}

fn model_prefix(first: Cut, second: Option<Cut>) -> Result<usize, &'static str> {
    const TABLE: &str = include_str!("crash_prefixes.txt");
    let ordinal = |point: Cut| {
        cuts()
            .position(|c| c.index == point.index && c.phase == point.phase)
            .ok_or("unknown crash point")
    };
    let row = TABLE
        .lines()
        .nth(ordinal(first)?)
        .ok_or("missing TLC row")?;
    let column = match second {
        Some(point) => ordinal(point)?.saturating_add(1),
        None => 0,
    };
    let digit = row.as_bytes().get(column).ok_or("missing TLC prefix")?;
    match digit {
        b'0' | b'1' | b'3' | b'4' => Ok(usize::from(digit.saturating_sub(b'0'))),
        _ => Err("invalid TLC prefix"),
    }
}

fn schedule(first: Cut, second: Option<Cut>, limit: usize) -> TestResult {
    let all: Vec<_> = (0..4).map(event).collect();
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("journal");
    let mut prefix = 0;
    for (round, cut) in std::iter::once(first).chain(second).enumerate() {
        crash(dir.path(), cut, limit)?;
        // Replaying an earlier group cannot roll back the previous prefix.
        prefix = prefix.max(cut.prefix);
        let modeled = model_prefix(first, if round == 0 { None } else { second })?;
        if prefix != modeled {
            return Err(format!("TLC disagreement {first:?} {second:?} round={round} expected={prefix} modeled={modeled}").into());
        }
        let journal = FjallJournal::open(&path, None)?;
        let actual = journal.events_for_run_full(RunId::new(73))?;
        if !actual.iter().eq(all.iter().take(modeled)) {
            return Err(format!("crash schedule {first:?} {second:?} at {cut:?} expected prefix={prefix} got={actual:?}").into());
        }
    }
    let journal = FjallJournal::open(&path, None)?;
    let retry = workload(limit)?;
    check_pending(&retry, 0)?;
    let Cut { index, phase, .. } = first;
    for (from, to) in GROUPS {
        let report = retry.flush_batch_durable(&journal)?;
        let count = to.saturating_sub(from);
        if (report.drained, report.written) != (count, count) {
            return Err(format!(
                "crash schedule group={index} phase={phase} split retry group {from}..{to} limit={limit} {report:?}"
            )
            .into());
        }
        check_pending(&retry, to)?;
        let visible = journal.events_for_run_full(RunId::new(73))?;
        if !visible.iter().eq(all.iter().take(prefix.max(to))) {
            return Err(format!("replay prefix diverged {first:?} {second:?} after {to}").into());
        }
    }
    drop(journal);
    let reopened = FjallJournal::open(&path, None)?;
    if reopened.events_for_run_full(RunId::new(73))? != all {
        return Err(format!("crash schedule {first:?} {second:?} retry diverged").into());
    }
    Ok(())
}

#[test]
fn durable_prefix_recovers_at_every_boundary() -> TestResult {
    let _guard = CRASH_MATRIX.lock().map_err(|_| "crash matrix poisoned")?;
    for limit in LIMITS {
        for first in cuts() {
            schedule(first, None, limit)
                .map_err(|err| format!("limit={limit} {first:?}: {err}"))?;
        }
    }
    projections::reopen()
}

#[test]
#[ignore = "full two-crash matrix runs in scripts/check-dst.sh"]
fn replay_survives_second_crash() -> TestResult {
    let _guard = CRASH_MATRIX.lock().map_err(|_| "crash matrix poisoned")?;
    for limit in LIMITS {
        for first in cuts() {
            for second in cuts() {
                schedule(first, Some(second), limit)
                    .map_err(|err| format!("limit={limit} {first:?} {second:?}: {err}"))?;
            }
        }
    }
    Ok(())
}
