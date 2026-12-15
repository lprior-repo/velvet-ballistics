use super::super::JournalSource;
use super::{DocKind, Document, SCHEMA_VERSION, Source, Verdict, finish, write_repro};
use serde_json::json;
use std::fmt::Write;
use std::fs;
use std::path::{Component, Path};
use vb_core::RunId;
use vb_storage::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
use vb_storage::recovery::{ActionReplayTracker, replay_events};
use vb_storage::{FjallJournal, JournalEvent, decode_journal_event, encode_record};

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod tests;

pub(super) fn run(
    root: &Path,
    signature: &str,
    run_id: &str,
    journal: &JournalSource,
    shrink: bool,
) -> Result<Verdict, String> {
    let run = run_id
        .parse::<std::num::NonZeroU64>()
        .map_err(|e| e.to_string())?;
    let id = RunId::new(run.get());
    let events = match journal {
        JournalSource::Database(db) => read_copy(root, db, id)?,
        JournalSource::Records(records) => decode(records, id)?,
    };
    let failure = replay_failure(&events);
    let matched = failure
        .as_deref()
        .filter(|message| message.contains(signature));
    let mut result = json!({
        "command": if shrink { "shrink" } else { "run" },
        "source": "workflow-replay", "run_id": run_id, "signature": signature,
        "original_events": events.len(), "failure": failure,
    });
    if let Some(expected) = matched
        && shrink
    {
        let minimal = minimize(&events, expected);
        let records = minimal.iter().map(encode).collect::<Result<Vec<_>, _>>()?;
        let decoded = decode(&records, id)?;
        if decoded != minimal || replay_failure(&decoded).as_deref() != Some(expected) {
            return Err("encoded journal did not reproduce the same failure".into());
        }
        let doc = Document {
            kind: DocKind::Repro,
            schema_version: SCHEMA_VERSION,
            source: Source::WorkflowReplay,
            signature: expected.to_owned(),
            package: None,
            target: None,
            input: None,
            artifact: None,
            run_id: Some(run.to_string()),
            db: None,
            events: Some(records),
            seed: None,
            test: None,
            case: None,
        };
        let repro = write_repro(root, &format!("workflow-{run}"), &doc)?;
        if let Some(fields) = result.as_object_mut() {
            fields.insert("repro".into(), json!(repro));
            fields.insert("minimized_events".into(), json!(minimal.len()));
        }
    }
    Ok(finish(matched.is_some(), result))
}

fn replay_failure(events: &[JournalEvent]) -> Option<String> {
    replay_events(events, &mut ActionReplayTracker::new(), &[])
        .err()
        .map(|err| err.to_string())
}

fn minimize<'a>(mut events: &'a [JournalEvent], expected: &str) -> &'a [JournalEvent] {
    let mut width = events.len().div_ceil(2);
    while width > 0 {
        let prefix = events.get(..events.len().saturating_sub(width));
        let suffix = events.get(width..);
        let reduced = [prefix, suffix].into_iter().flatten().find(|window| {
            !window.is_empty() && replay_failure(window).as_deref() == Some(expected)
        });
        if let Some(window) = reduced {
            events = window;
        } else {
            width >>= 1;
        }
    }
    events
}

fn encode(event: &JournalEvent) -> Result<String, String> {
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )
    .map_err(|e| e.to_string())?;
    let mut encoded = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        write!(encoded, "{byte:02x}").map_err(|e| e.to_string())?;
    }
    Ok(encoded)
}

fn decode(records: &[String], id: RunId) -> Result<Vec<JournalEvent>, String> {
    records
        .iter()
        .map(|record| {
            let (pairs, remaining) = record.as_bytes().as_chunks::<2>();
            if !remaining.is_empty() {
                return Err("odd-length journal record".into());
            }
            let bytes = pairs
                .iter()
                .map(|pair| {
                    let text = std::str::from_utf8(pair).map_err(|err| err.to_string())?;
                    u8::from_str_radix(text, 16).map_err(|err| err.to_string())
                })
                .collect::<Result<Vec<_>, _>>()?;
            let (_, event) =
                decode_journal_event(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
                    .map_err(|err| err.to_string())?;
            if event.run_id() != id {
                return Err("foreign run in repro".into());
            }
            Ok(event)
        })
        .collect()
}

fn read_copy(root: &Path, db: &str, id: RunId) -> Result<Vec<JournalEvent>, String> {
    let source = root.join(db);
    if db.is_empty()
        || !Path::new(db)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        || source.canonicalize().map_err(|err| err.to_string())? != source
    {
        return Err("expected a workspace-relative journal directory".into());
    }
    let lock_path = source.join(".process.lock");
    if !lock_path
        .symlink_metadata()
        .is_ok_and(|info| info.is_file())
    {
        return Err("missing journal lock file".into());
    }
    let lock = fs::File::open(lock_path).map_err(|err| err.to_string())?;
    lock.try_lock_shared()
        .map_err(|err| format!("journal in use: {err}"))?;
    let scratch = root.join(super::WORK_DIR);
    if scratch.starts_with(&source) {
        return Err("journal overlaps scratch".into());
    }
    fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    let copy = tempfile::tempdir_in(&scratch).map_err(|e| e.to_string())?;
    copy_snapshot(&source, copy.path()).map_err(|e| e.to_string())?;
    drop(lock);
    let journal = FjallJournal::open(copy.path(), None).map_err(|e| e.to_string())?;
    journal.events_for_run_full(id).map_err(|e| e.to_string())
}

fn copy_snapshot(source: &Path, destination: &Path) -> std::io::Result<()> {
    let mut pending = vec![(source.to_path_buf(), destination.to_path_buf())];
    let mut bytes_left = 1_u64 << 30;
    let mut entries_left = 65_536_u32;
    while let Some((src, dst)) = pending.pop() {
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            entries_left = entries_left
                .checked_sub(1)
                .ok_or_else(|| std::io::Error::other("snapshot file limit"))?;
            let kind = entry.file_type()?;
            let out = dst.join(entry.file_name());
            if kind.is_dir() {
                fs::create_dir(&out)?;
                pending.push((entry.path(), out));
            } else if kind.is_file() {
                bytes_left = bytes_left
                    .checked_sub(entry.metadata()?.len())
                    .ok_or_else(|| std::io::Error::other("snapshot size limit"))?;
                fs::copy(entry.path(), out)?;
            } else {
                return Err(std::io::Error::other("unexpected journal file type"));
            }
        }
    }
    Ok(())
}
