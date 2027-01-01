//! Fjall 3.1.13 journal suffix-loss model. Only touch a fresh, stopped child database.
//! The first group was synced. The next pair requested a buffer flush with no durability barrier.
use super::{Cut, FjallJournal, JournalWriterQueue, RunId, TestResult, crash, event, workload};
use std::{fs, io::Read, path::Path};

pub(super) const IDEMPOTENT: i32 = 90;
pub(super) const BUFFERED: i32 = 89;
const WAL: &str = "journal/0.jnl";
const MAGIC: &[u8] = b"FJL\x03";
const LIMIT: u64 = 64 * 1024;

// Fjall zero-fills preallocated space. Both observed boundaries must have
// complete batch trailers and fit comfortably inside the bounded fixture.
fn logical_bytes(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(LIMIT).read_to_end(&mut bytes)?;
    let end = bytes
        .iter()
        .rposition(|b| *b != 0)
        .ok_or_else(|| std::io::Error::other("empty WAL"))?
        .saturating_add(1);
    bytes.truncate(end);
    if !bytes.ends_with(MAGIC) || end >= 32_768 {
        return Err(std::io::Error::other("unexpected Fjall journal layout"));
    }
    Ok(bytes)
}

pub(super) fn write_fixture(journal: &FjallJournal, queue: &JournalWriterQueue) -> TestResult {
    // The sync comes with the batch, or as a call of its own behind it.
    let report = if std::env::var_os("VB_CRASH_SYNC_ALONE").is_some() {
        let report = queue.flush_batch(journal)?;
        journal.persist_strict()?;
        report
    } else {
        queue.flush_batch_durable(journal)?
    };
    if report.drained != 1 {
        return Err("unexpected durable group".into());
    }
    let base = logical_bytes(Path::new(WAL))?;
    if queue.flush_batch(journal)?.drained != 2 {
        return Err("expected one atomic pair".into());
    }
    fs::write("synced-prefix", base)?;
    std::process::exit(BUFFERED);
}

fn check_cut(
    keep: usize,
    expected_size: Option<usize>,
) -> Result<usize, Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    crash(
        root,
        Cut {
            index: 1,
            phase: BUFFERED,
            prefix: 1,
        },
        1,
    )?;
    let wal = root.join(WAL);
    let base = fs::read(root.join("synced-prefix"))?;
    let bytes = logical_bytes(&wal)?;
    let tail = bytes
        .strip_prefix(base.as_slice())
        .ok_or("synced bytes changed")?;
    let size = tail.len();
    // Start tag, item count, sequence, items, end tag, checksum and magic.
    if !(27..=1024).contains(&size)
        || tail.first() != Some(&1)
        || tail.get(size.saturating_sub(13)) != Some(&3)
        || tail.windows(MAGIC.len()).filter(|w| *w == MAGIC).count() != 1
        || expected_size.is_some_and(|previous| size != previous)
        || keep > size
    {
        return Err(format!("unexpected WAL tail size={size} keep={keep}").into());
    }
    let db = root.join("journal");
    let mut segments = 0_usize;
    for (index, entry) in fs::read_dir(&db)?.take(65).enumerate() {
        if index >= 64 {
            return Err("unexpected fixture directory size".into());
        }
        let entry = entry?;
        if entry.path().extension().is_some_and(|ext| ext == "jnl") {
            segments = segments.saturating_add(1);
        }
    }
    if segments != 1 {
        return Err("expected a single WAL segment".into());
    }
    {
        let file = fs::OpenOptions::new().write(true).open(wal)?;
        file.set_len(u64::try_from(
            base.len().checked_add(keep).ok_or("offset overflow")?,
        )?)?;
        file.sync_all()?;
    }
    let journal = FjallJournal::open(&db, None)?;
    let actual = journal.events_for_run_full(RunId::new(73))?;
    let visible = if keep == size { 3 } else { 1 };
    if actual != (0..visible).map(event).collect::<Vec<_>>() {
        return Err(format!("torn WAL {keep}/{size} recovered {actual:?}").into());
    }
    let retry = workload(1)?;
    for count in [1, 2, 1] {
        if retry.flush_batch_durable(&journal)?.drained != count {
            return Err(format!("split retry after WAL cut {keep}/{size}").into());
        }
    }
    drop(journal);
    let reopened = FjallJournal::open(&db, None)?;
    if reopened.events_for_run_full(RunId::new(73))? != (0..4).map(event).collect::<Vec<_>>() {
        return Err(format!("replay diverged after WAL cut {keep}/{size}").into());
    }
    Ok(size)
}

#[test]
#[ignore = "all byte offsets run in scripts/check-dst.sh"]
fn every_buffered_tail_prefix_recovers_whole_groups() -> TestResult {
    let _guard = super::CRASH_MATRIX
        .lock()
        .map_err(|_| "crash matrix poisoned")?;
    let size = check_cut(0, None)?;
    for keep in 1..=size {
        check_cut(keep, Some(size)).map_err(|error| format!("WAL cut {keep}/{size}: {error}"))?;
    }
    Ok(())
}

#[test]
fn journaled_pair_survives_process_exit_without_destructors() -> TestResult {
    let _guard = super::CRASH_MATRIX
        .lock()
        .map_err(|_| "crash matrix poisoned")?;
    let temp = tempfile::tempdir()?;
    crash(
        temp.path(),
        Cut {
            index: 1,
            phase: BUFFERED,
            prefix: 1,
        },
        1,
    )?;
    let reopened = FjallJournal::open(temp.path().join("journal"), None)?;
    check_assert_eq!(
        reopened.events_for_run_full(RunId::new(73))?,
        (0..3).map(event).collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn journaled_duplicate_flushes_visible_but_unbuffered_row() -> TestResult {
    let _guard = super::CRASH_MATRIX
        .lock()
        .map_err(|_| "crash matrix poisoned")?;
    let temp = tempfile::tempdir()?;
    crash(
        temp.path(),
        Cut {
            index: 0,
            phase: IDEMPOTENT,
            prefix: 0,
        },
        1,
    )?;
    let reopened = FjallJournal::open(temp.path().join("journal"), None)?;
    check_assert_eq!(
        reopened.events_for_run_full(RunId::new(73))?,
        vec![event(0)]
    );
    Ok(())
}
