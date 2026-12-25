#![forbid(unsafe_code)]

mod trim_check;

use crate::app_impl::prelude::*;
use crate::doctor_helpers::cmd_doctor_without_db;

use trim_check::{print_trim_summary_text, run_trim_eligibility_check};

#[cfg(test)]
mod tests;

pub(crate) fn open_doctor_journal(
    db: &std::path::Path,
) -> Result<vb_storage::FjallJournal, vb_storage::JournalError> {
    for delay in [
        std::time::Duration::from_millis(5),
        std::time::Duration::from_millis(25),
    ] {
        match vb_storage::FjallJournal::open(db, None) {
            Ok(journal) => return Ok(journal),
            Err(vb_storage::JournalError::ProcessLockHeld { .. }) => std::thread::sleep(delay),
            Err(err) => return Err(err),
        }
    }

    vb_storage::FjallJournal::open(db, None)
}

pub(crate) fn cmd_doctor(db: Option<&std::path::Path>, output: OutputFormat) -> ExitCode {
    let Some(db) = db else {
        return cmd_doctor_without_db(output);
    };

    let mut checks = Vec::new();

    let journal = match open_doctor_journal(db) {
        Ok(j) => {
            checks.push(serde_json::json!({
                "check": "open_journal",
                "status": "pass",
                "message": format!("journal opened at {}", db.display())
            }));
            j
        }
        Err(e) => {
            return report_doctor_failure(
                serde_json::json!({
                    "check": "open_journal",
                    "status": "fail",
                    "message": format!("cannot open journal at {}: {e}", db.display())
                }),
                format!("FAIL: cannot open journal at {}: {e}", db.display()),
                checks,
                output,
            );
        }
    };

    if let Err(e) = journal.persist_strict() {
        return report_doctor_failure(
            serde_json::json!({
                "check": "strict_persist",
                "status": "fail",
                "message": format!("strict persist failed: {e}")
            }),
            format!("FAIL: strict persist failed: {e}"),
            checks,
            output,
        );
    }
    checks.push(serde_json::json!({
        "check": "strict_persist",
        "status": "pass",
        "message": "strict persist succeeded"
    }));

    // The probe is a blob, not a run row: startup discovery never reads the blob keyspace, so
    // nothing doctor writes can make `ipc-serve` refuse to start, even if doctor dies midway.
    let probe = doctor_probe_blob();
    if let Err(failure) = probe_blob_write(&journal, &probe) {
        return report_doctor_failure(failure.entry, failure.text_line, checks, output);
    }
    checks.push(serde_json::json!({
        "check": "append_event",
        "status": "pass",
        "message": "journal write probe succeeded"
    }));

    if let Err(failure) = probe_blob_read_back_and_remove(&journal, &probe) {
        return report_doctor_failure(failure.entry, failure.text_line, checks, output);
    }
    checks.push(serde_json::json!({
        "check": "read_back_event",
        "status": "pass",
        "message": "journal read-back and removal succeeded"
    }));

    match run_trim_eligibility_check(&journal) {
        Ok(entry) => checks.push(entry),
        Err(failure) => {
            return report_doctor_failure(failure.entry, failure.text_line, checks, output);
        }
    }

    checks.push(serde_json::json!({
        "check": "all",
        "status": "pass",
        "message": "all checks passed"
    }));

    if output != OutputFormat::Text {
        emit_json_or_return!(
            &serde_json::json!({
                "success": true,
                "checks": checks
            }),
            output,
        );
    } else {
        print_trim_summary_text(&journal);
        outln!("doctor: all checks passed");
    }
    ExitCode::SUCCESS
}

struct DoctorFailure {
    entry: serde_json::Value,
    text_line: String,
}

fn report_doctor_failure(
    entry: serde_json::Value,
    text_line: String,
    mut checks: Vec<serde_json::Value>,
    output: OutputFormat,
) -> ExitCode {
    checks.push(entry);
    if output != OutputFormat::Text {
        json_error(
            &serde_json::json!({
                "success": false,
                "checks": checks
            }),
            output,
        );
    } else {
        errln!("{text_line}");
    }
    CliExitCode::StorageError.into()
}

fn doctor_probe_blob() -> vb_storage::BlobRecord {
    let bytes = unique_doctor_run_id().to_le_bytes().to_vec();
    vb_storage::BlobRecord {
        digest: *blake3::hash(&bytes).as_bytes(),
        bytes,
    }
}

fn probe_failure(check: &str, reason: String) -> DoctorFailure {
    DoctorFailure {
        entry: serde_json::json!({
            "check": check,
            "status": "fail",
            "message": reason.clone()
        }),
        text_line: format!("FAIL: {reason}"),
    }
}

fn probe_blob_write(
    journal: &vb_storage::FjallJournal,
    probe: &vb_storage::BlobRecord,
) -> Result<(), DoctorFailure> {
    journal
        .put_blob(probe)
        .map_err(|e| probe_failure("append_event", format!("cannot write probe blob: {e}")))
}

fn probe_blob_read_back_and_remove(
    journal: &vb_storage::FjallJournal,
    probe: &vb_storage::BlobRecord,
) -> Result<(), DoctorFailure> {
    match journal.blob(probe.digest) {
        Ok(Some(record)) if record.bytes == probe.bytes => {}
        Ok(_) => {
            return Err(probe_failure(
                "read_back_event",
                "probe blob not found after write".to_owned(),
            ));
        }
        Err(e) => {
            return Err(probe_failure(
                "read_back_event",
                format!("cannot read probe blob: {e}"),
            ));
        }
    }
    journal
        .trim_blob(probe.digest)
        .map_err(|e| probe_failure("read_back_event", format!("cannot remove probe blob: {e}")))?;
    journal.persist_strict().map_err(|e| {
        probe_failure(
            "read_back_event",
            format!("cannot persist probe removal: {e}"),
        )
    })
}
