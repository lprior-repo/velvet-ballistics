//! Check every projected RetryJournal transition against the production journal and queue.
//! One fresh run per input isolates histories within a temporary Fjall database.
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Write},
    path::Path,
};
use vb_core::{ActionId, RunId, StepIdx};
use vb_storage::{
    EventSeq, FjallJournal, JournalError, JournalEvent, JournalWriterQueue, StorageLimits,
    codec::decode_journal_event,
    constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

type Rows = [Option<JournalEvent>; 2];
type Counts = BTreeMap<(u8, u8, u8), usize>;

// With n events per sequence, there are 1+2n+2n² insertion histories,
// two modes and 2n candidates. Unique valid inputs fill the domain at
// 656 cases for n=4 and 4640 for n=8.
const CASES: u64 = 5_296;
const MAX_BYTES: usize = 131_072;

fn projection(path: &Path) -> Result<String> {
    let mut input = String::new();
    input.try_reserve_exact(MAX_BYTES + 1)?;
    File::open(path)?
        .take(u64::try_from(MAX_BYTES + 1)?)
        .read_to_string(&mut input)?;
    if input.len() > MAX_BYTES {
        return Err("oversized projection".into());
    }
    if !input.ends_with('\n') || input.contains('\r') {
        return Err("expected LF-terminated records".into());
    }
    if u64::try_from(input.lines().count())? != CASES {
        return Err(format!("expected {CASES} RetryJournal transitions").into());
    }
    Ok(input)
}

fn parse_row(line: &str) -> Result<[u8; 8]> {
    let mut fields = [0; 8];
    let mut parts = line.split(' ');
    for field in &mut fields {
        let raw = parts.next().ok_or("too few fields")?;
        if raw.len() > 2 || raw.starts_with('+') || (raw.len() > 1 && raw.starts_with('0')) {
            return Err("noncanonical event field".into());
        }
        *field = raw.parse::<u8>()?;
    }
    if parts.next().is_some() {
        return Err("too many fields".into());
    }
    Ok(fields)
}

fn event(run: RunId, code: u8, width: u8) -> Result<JournalEvent> {
    let bits = code.checked_sub(1).ok_or("missing event")?;
    let field = |mask: u8| if bits & mask == 0 { 1_u8 } else { 2_u8 };
    if bits >= 16 || field(1) > width {
        return Err(format!("event {code} outside width {width}").into());
    }
    // Step is already one-based. Map each model action and attempt to 1 or 2.
    Ok(JournalEvent::ActionFailedEvent {
        run,
        seq: EventSeq::new(u64::from(bits >> 3)),
        step: StepIdx::new(field(1).into()),
        action: ActionId::new(field(2).into()),
        attempt: field(4).into(),
    })
}

fn read_row(db: &FjallJournal, run: RunId, seq: u64) -> Result<Option<JournalEvent>> {
    let Some(bytes) = db.get_event_bytes(run, EventSeq::new(seq))? else {
        return Ok(None);
    };
    let (header, row) =
        decode_journal_event(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    if header.sequence != seq || row.seq().get() != seq || row.run_id() != run {
        return Err(format!("key or envelope mismatch at sequence {seq}").into());
    }
    Ok(Some(row))
}

// Sequence 1 may be inserted before sequence 0. Full contiguous replay would
// reject that prefix. Read the two physical keys and check each envelope.
fn rows(db: &FjallJournal, run: RunId) -> Result<Rows> {
    let actual = [read_row(db, run, 0)?, read_row(db, run, 1)?];
    match db.events_for_run_full(run) {
        Err(JournalError::SequenceGap {
            expected,
            actual: found,
        }) if matches!(actual, [None, Some(_)])
            && expected == EventSeq::new(0)
            && found == EventSeq::new(1) => {}
        Ok(events)
            if !matches!(actual, [None, Some(_)]) && events.iter().eq(actual.iter().flatten()) => {}
        other => {
            return Err(format!("unexpected contiguous replay for {actual:?}: {other:?}").into());
        }
    }
    Ok(actual)
}

fn check_pending(queue: &JournalWriterQueue, event: &JournalEvent, pending: bool) -> Result {
    let counts = queue.pending_profile_counts()?;
    let high = queue.pending_high_water_for_run(event.run_id())?;
    if (counts.journaled, counts.strict, high)
        != (usize::from(pending), 0, pending.then_some(event.seq()))
    {
        return Err("wrong queue counts or high water".into());
    }
    Ok(())
}

fn apply(db: &FjallJournal, candidate: &JournalEvent, queued: bool) -> Result<bool> {
    if !queued {
        return classify(db.append_journaled(candidate), candidate);
    }
    let queue = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
    queue.enqueue_journaled(candidate.clone())?;
    check_pending(&queue, candidate, true)?;
    let flushed = queue.flush_batch(db);
    check_pending(&queue, candidate, flushed.is_err())?;
    // The report counts retired queue entries, even on exact redelivery.
    if let Ok(report) = &flushed
        && (report.drained, report.written) != (1, 1)
    {
        return Err(format!("wrong flush report: {report:?}").into());
    }
    classify(flushed.map(|_| ()), candidate)
}

fn classify(
    result: std::result::Result<(), JournalError>,
    candidate: &JournalEvent,
) -> Result<bool> {
    match result {
        Ok(()) => Ok(true),
        Err(JournalError::DuplicateEvent { run, seq })
            if run == candidate.run_id() && seq == candidate.seq() =>
        {
            Ok(false)
        }
        Err(other) => Err(other.into()),
    }
}

fn seed_history(db: &FjallJournal, run: RunId, width: u8, history: [u8; 2]) -> Result<Rows> {
    let mut expected = [None, None];
    if rows(db, run)? != expected {
        return Err("run already populated".into());
    }
    for prior in history.into_iter().filter(|c| *c != 0) {
        let row = event(run, prior, width)?;
        let slot = expected
            .get_mut(usize::try_from(row.seq().get())?)
            .ok_or("bad history key")?;
        if slot.is_some() {
            return Err("history must contain distinct keys".into());
        }
        db.append_journaled(&row)?;
        *slot = Some(row);
        if rows(db, run)? != expected {
            return Err("history differs from assumed rows".into());
        }
    }
    Ok(expected)
}

fn transition(db: &FjallJournal, run: RunId, fields: [u8; 8]) -> Result {
    let [width, h1, h2, mode, code, result, post0, post1] = fields;
    if !(1..=2).contains(&width) || mode > 1 || (h1 == 0 && h2 != 0) {
        return Err("invalid width, mode or history".into());
    }
    let expected = seed_history(db, run, width, [h1, h2])?;
    let candidate = event(run, code, width)?;
    let previous = expected
        .get(usize::try_from(candidate.seq().get())?)
        .ok_or("bad candidate key")?;
    let accepted = apply(db, &candidate, mode == 1)?;
    let observed = match (accepted, previous) {
        (true, None) => 1,
        (true, Some(row)) if mode == 1 && *row == candidate => 2,
        (false, Some(_)) => 3,
        _ => return Err("unexpected duplicate or insert".into()),
    };
    if observed != result {
        return Err(format!("production outcome {observed}, TLC expected {result}").into());
    }
    let decode = |c: u8| (c != 0).then(|| event(run, c, width)).transpose();
    let wanted = [decode(post0)?, decode(post1)?];
    let actual = rows(db, run)?;
    if actual != wanted {
        return Err(format!("post-state {actual:?}, TLC expected {wanted:?}").into());
    }
    Ok(())
}

fn run_cases(db: &FjallJournal, input: &str) -> Result<Counts> {
    let mut last = None;
    let mut counts = Counts::new();
    for (id, line) in (1..=CASES).zip(input.lines()) {
        let fields = parse_row(line).map_err(|e| format!("row {id}: {e}"))?;
        let [width, first, second, mode, candidate, result, _, _] = fields;
        let key = (width, first, second, mode, candidate);
        if last.is_some_and(|prior| prior >= key) {
            return Err(format!("unordered or repeated input at row {id}").into());
        }
        last = Some(key);
        transition(db, RunId::new(id), fields).map_err(|e| format!("row {id} [{line}]: {e}"))?;
        let n = counts.entry((width, mode, result)).or_default();
        *n = n.checked_add(1).ok_or("case count overflow")?;
    }
    Ok(counts)
}

fn check_counts(counts: &Counts) -> Result {
    let expected = Counts::from([
        ((1, 0, 1), 40),
        ((1, 0, 3), 288),
        ((1, 1, 1), 40),
        ((1, 1, 2), 72),
        ((1, 1, 3), 216),
        ((2, 0, 1), 144),
        ((2, 0, 3), 2176),
        ((2, 1, 1), 144),
        ((2, 1, 2), 272),
        ((2, 1, 3), 1904),
    ]);
    if counts != &expected {
        return Err(format!("unexpected RetryJournal outcome counts {counts:?}").into());
    }
    Ok(())
}

pub(super) fn replay(path: &Path) -> Result<()> {
    let input = projection(path)?;
    let dir = tempfile::tempdir()?;
    let db = FjallJournal::open(dir.path(), None)?;
    let counts = run_cases(&db, &input);
    drop(db);
    dir.close()?;
    let counts = counts?;
    check_counts(&counts)?;
    writeln!(
        std::io::stdout().lock(),
        "RetryJournal: {CASES} fresh runs, counts by (width, mode, outcome): {counts:?}"
    )?;
    writeln!(
        std::io::stdout().lock(),
        "RetryJournal replay passed {CASES} transitions"
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
