use crate::app_impl::prelude::*;

fn read_diff_run(
    journal: &vb_storage::FjallJournal,
    run: vb_core::RunId,
    run_id: &str,
    output: OutputFormat,
) -> Result<Vec<vb_storage::JournalEvent>, ExitCode> {
    let (code, status, message) = match commands_diff::diff_run_events(journal, run) {
        Ok(Some(events)) => return Ok(events),
        Ok(None) => (
            CliExitCode::ValidationFailed,
            "not_found",
            format!("run {run_id}: no events found"),
        ),
        Err(error) => (
            CliExitCode::StorageError,
            "storage_error",
            format!("error reading run {run_id}: {error}"),
        ),
    };
    if output == OutputFormat::Text {
        errln!("{message}");
    } else {
        json_error(
            &serde_json::json!({
                "success": false, "run_id": run_id, "status": status, "error": message
            }),
            output,
        );
    }
    Err(code.into())
}

pub(crate) fn cmd_diff(
    run_a: &str,
    run_b: &str,
    db: &std::path::Path,
    output: OutputFormat,
) -> ExitCode {
    let rid_a = match parse_run_id(run_a, output) {
        Ok(id) => id,
        Err(code) => return code,
    };
    let rid_b = match parse_run_id(run_b, output) {
        Ok(id) => id,
        Err(code) => return code,
    };

    if let Err(code) = check_journal_dir(db, output) {
        return code;
    }

    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(j) => j,
        Err(e) => {
            if output != OutputFormat::Text {
                json_error(
                    &serde_json::json!({"success": false, "error": format!("error opening journal at {}: {e}", db.display())}),
                    output,
                );
            } else {
                errln!("error opening journal at {}: {e}", db.display());
            }
            return CliExitCode::StorageError.into();
        }
    };

    let events_a = match read_diff_run(&journal, rid_a, run_a, output) {
        Ok(events) => events,
        Err(code) => return code,
    };
    let events_b = match read_diff_run(&journal, rid_b, run_b, output) {
        Ok(events) => events,
        Err(code) => return code,
    };
    let result = commands_diff::compute_diff(&events_a, &events_b);

    match output {
        OutputFormat::Yaml | OutputFormat::Postcard => {
            emit_json_or_return!(
                &serde_json::json!({
                    "schema_version": cli_envelope::SCHEMA_VERSION,
                    "kind": "diff_report",
                    "run_a": run_a,
                    "run_b": run_b,
                    "events_a": result.events_a,
                    "events_b": result.events_b,
                    "diffs": result.diffs,
                    "total_differences": result.diffs.len()
                }),
                output,
            );
        }
        OutputFormat::Text => {
            outln!("diff: run {run_a} vs run {run_b}");
            outln!("  events: {} vs {}", result.events_a, result.events_b);
            if result.diffs.is_empty() {
                outln!("  no differences found");
            } else {
                for diff in &result.diffs {
                    print_diff_entry(diff);
                }
                outln!("  {} difference(s) total", result.diffs.len());
            }
        }
    }
    CliExitCode::Success.into()
}

pub(crate) fn print_diff_entry(diff: &serde_json::Value) {
    let kind = str_field(diff, "kind", "unknown");
    match kind {
        "missing_run" => {
            outln!("  run is missing from both event streams");
        }
        "only_in_a" => {
            let idx = u64_field(diff, "index");
            outln!("  [{idx}] - only in run A");
        }
        "only_in_b" => {
            let idx = u64_field(diff, "index");
            outln!("  [{idx}] + only in run B");
        }
        "changed" => {
            let idx = u64_field(diff, "index");
            outln!("  [{idx}] ~ changed");
        }
        "step_missing_in_b" => {
            let s = u64_field(diff, "step");
            outln!("  step {s}: - present in run A only");
        }
        "step_missing_in_a" => {
            let s = u64_field(diff, "step");
            outln!("  step {s}: + present in run B only");
        }
        "step_outcome_differs" => {
            let s = u64_field(diff, "step");
            let oa = str_field(diff, "outcome_a", "?");
            let ob = str_field(diff, "outcome_b", "?");
            outln!("  step {s}: ~ {oa} vs {ob}");
        }
        "slot_missing_in_b" => {
            let s = u64_field(diff, "slot");
            outln!("  slot {s}: - present in run A only");
        }
        "slot_missing_in_a" => {
            let s = u64_field(diff, "slot");
            outln!("  slot {s}: + present in run B only");
        }
        "slot_value_differs" => {
            let s = u64_field(diff, "slot");
            let va = str_field(diff, "value_a", "?");
            let vb = str_field(diff, "value_b", "?");
            outln!("  slot {s}: ~ {va} vs {vb}");
        }
        _ => {
            outln!("  unknown diff kind: {kind}");
        }
    }
}

fn str_field<'value>(
    value: &'value serde_json::Value,
    field: &str,
    fallback: &'static str,
) -> &'value str {
    value
        .get(field)
        .and_then(|entry| entry.as_str())
        .map_or(fallback, std::convert::identity)
}

fn u64_field(value: &serde_json::Value, field: &str) -> u64 {
    value
        .get(field)
        .and_then(|entry| entry.as_u64())
        .map_or(0, std::convert::identity)
}
