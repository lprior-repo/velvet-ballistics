//! Validate caller wiring and Verus JSON for the production binding gates.
#![forbid(unsafe_code)]

#[path = "dst-verus/timer.rs"]
mod timer;
#[path = "dst-verus/writer.rs"]
mod writer;

use regex::Regex;
use serde::Deserialize;
use std::io::Write;
use std::{collections::BTreeMap, fs, io, path::Path, process::ExitCode};

type Check = Result<(), Box<dyn std::error::Error>>;

fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn wired(source: &str, name: &str, expected: &str) -> bool {
    source.matches(&format!("fn {name}(")).count() == 1 && source.contains(&normalize(expected))
}

fn queue(source: &str, proof: &str, path: &Regex) -> Check {
    if path.is_match(source) {
        return Err("ERROR: queue writer path override".into());
    }
    if !source.starts_with("mod selection; use self::selection::{Selection, select_group};") {
        return Err("ERROR: queue selection import mismatch".into());
    }
    let expected = "
pub(super) fn selected_flush_len(
    state: &JournalWriterQueueState,
    batch_size: usize,
) -> Result<usize, JournalError> {
    let mut selected = 0usize;
    while selected < batch_size {
        let Some(item) = state.pending.get(selected) else {
            break;
        };
        let span = queued_event_span(item)?;
        match select_group(selected, span, state.pending.len(), batch_size) {
            Selection::Overflow => return Err(JournalError::QueueCapacity),
            Selection::Invalid => return Err(JournalError::WriteLockPoisoned),
            Selection::Stop => break,
            Selection::Advance(candidate) => selected = candidate,
        }
    }
    Ok(selected)
}
";
    if !wired(source, "selected_flush_len", expected) {
        return Err("ERROR: queue selection wiring mismatch".into());
    }
    let target =
        r#"#[path = "../../crates/vb_storage/src/queue/writer/group/selection.rs"] mod selection;"#;
    if !proof.contains(target) || path.find_iter(proof).count() != 1 {
        return Err("ERROR: queue proof path mismatch".into());
    }
    if !proof.contains("let result = selection::select_group(0, span, pending, 1);") {
        return Err("ERROR: queue proof call mismatch".into());
    }
    Ok(())
}

fn reservation(source: &str, proof: &str, path: &Regex) -> Check {
    let without_tests = source.replace(r#"#[path = "budget/tests.rs"] mod tests;"#, "");
    if source.matches("mod dimension;").count() != 1 || path.is_match(&without_tests) {
        return Err("ERROR: reservation production path mismatch".into());
    }
    for (name, error) in [("add_dim", "Overflow"), ("sub_dim", "Underflow")] {
        let expected = format!(
            "
        pub(super) fn {name}(
            current: u64,
            requested: u64,
            resource: &'static str,
        ) -> Result<u64, AggregateBudgetError> {{
            dimension::{name}(
                current,
                requested,
                AggregateBudgetError::{error} {{ resource }},
            )
        }}
"
        );
        if !wired(source, name, &expected) {
            return Err("ERROR: reservation wiring mismatch".into());
        }
    }
    let capacity = "
    pub(super) fn check_capacity(
        resource: &'static str,
        requested: u64,
        available: u64,
    ) -> Result<(), AggregateBudgetError> {
        if !dimension::fits(requested, available) {
            Err(AggregateBudgetError::CapacityExceeded {
                resource,
                requested,
                available,
            })
        } else {
            Ok(())
        }
    }
";
    if !wired(source, "check_capacity", capacity) {
        return Err("ERROR: reservation wiring mismatch".into());
    }
    let target = r#"#[path = "../../crates/vb_core/src/budget/dimension.rs"] mod dimension;"#;
    if !proof.contains(target) || path.find_iter(proof).count() != 1 {
        return Err("ERROR: reservation proof path mismatch".into());
    }
    let calls = [
        "match dimension::add_dim(current, requested, ())",
        "Ok(total) if dimension::fits(total, limit) => (true, total)",
        "let (accepted, total) = reserve(current, requested, limit);",
        "dimension::sub_dim(total, requested, ())",
    ];
    if calls.iter().any(|call| proof.matches(*call).count() != 1) {
        return Err("ERROR: reservation proof call mismatch".into());
    }
    Ok(())
}

fn source(label: &str, caller: &str, proof: &str, body: &str) -> Check {
    for file in [caller, proof, body] {
        if !Path::new(file).is_file() {
            return Err(format!("ERROR: missing {label} source {file}").into());
        }
    }
    let path = Regex::new(r"\bpath\s*=")?;
    let production = normalize(&fs::read_to_string(caller)?);
    let wrapper = normalize(&fs::read_to_string(proof)?);
    match label {
        "queue" => queue(&production, &wrapper, &path),
        "reservation" => reservation(&production, &wrapper, &path),
        "timer" => timer::check(Path::new(caller), &wrapper, &path),
        _ => Err("unknown source label".into()),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Report {
    verification_results: Status,
    func_details: Option<BTreeMap<String, serde::de::IgnoredAny>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Status {
    success: bool,
    is_verifying_entire_crate: bool,
    encountered_error: Option<bool>,
    encountered_vir_error: bool,
    errors: usize,
    verified: usize,
}

fn report(label: &str, proof: &str, names: &[String]) -> Check {
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    let stem = Path::new(proof)
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("invalid proof path")?;
    let details = report.func_details.ok_or("missing func-details")?;
    if status.success
        && status.is_verifying_entire_crate
        && status.encountered_error == Some(false)
        && !status.encountered_vir_error
        && status.errors == 0
        && status.verified >= names.len()
        && !names.is_empty()
        && names
            .iter()
            .all(|name| details.contains_key(&format!("{stem}::{name}")))
    {
        Ok(())
    } else {
        Err(format!("Incomplete {label} production verification").into())
    }
}

fn postcondition_at(diagnostic: &str, body: &str) -> bool {
    let marker = format!("{body}:");
    let mut lines = diagnostic.lines();
    while let Some(message) = lines.next() {
        if message != "error: postcondition not satisfied" {
            continue;
        }
        let Some(location) = lines
            .next()
            .and_then(|line| line.trim().strip_prefix("--> "))
        else {
            continue;
        };
        let Some((parent, _)) = location.rsplit_once(&marker) else {
            continue;
        };
        if !parent.is_empty() && !parent.ends_with('/') {
            continue;
        }
        if !body.ends_with("/queue_crash.rs") {
            return true;
        }
        // Reject an unrelated failed lemma even when the error total is one.
        if lines
            .clone()
            .take_while(|line| !line.is_empty())
            .any(|line| line.contains("pub proof fn mixed_run_projection("))
        {
            return true;
        }
    }
    false
}
fn failure(body: &str) -> Check {
    let diagnostic = fs::read_to_string("failure.log")?;
    if !postcondition_at(&diagnostic, body) {
        return Err(diagnostic.into());
    }
    let report: Report = serde_json::from_reader(io::stdin().lock())?;
    let status = report.verification_results;
    let expected = if body.ends_with("/dimension.rs") {
        4
    } else if body.ends_with("/shard/timer_authority.rs") {
        3
    } else {
        6
    };
    if !status.success
        && !status.encountered_vir_error
        && status.errors == 1
        && status.is_verifying_entire_crate
        && status.verified == expected
    {
        Ok(())
    } else {
        Err("Unexpected Verus diagnostic".into())
    }
}

fn run(args: &[String]) -> Check {
    match args {
        [cmd, queue, parent, flush] if cmd == "writer" => writer::check(queue, parent, flush),
        [cmd, label, caller, proof, body] if cmd == "source" => source(label, caller, proof, body),
        [cmd, label, proof, names @ ..] if cmd == "report" => report(label, proof, names),
        [cmd, body] if cmd == "failure" => failure(body),
        _ => Err("invalid dst-verus arguments".into()),
    }
}

fn main() -> ExitCode {
    match run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(std::io::stderr().lock(), "{error}").unwrap_or_default();
            ExitCode::FAILURE
        }
    }
}
