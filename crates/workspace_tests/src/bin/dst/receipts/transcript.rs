//! The shard command writes libtest's pretty output to stdout. Cargo progress
//! and target paths are on stderr and are deliberately outside this grammar.
use super::{Check, number};
use crate::runner::RUNTIME;
use std::collections::BTreeSet;

const ADMISSION: &str = "seeded_aggregate_admission_history";
const ADMISSION_CHECKS: [&str; 6] = [
    "incident_limit_refuses_overcommit_and_shrink_until_release",
    "refused_admission_header_never_publishes_submission",
    "rejected_submission_releases_only_its_own_charge",
    "cold_recovery::cold_recovery_refusals_preserve_ticket_and_release_budget",
    "shard_reservations::recovery_matrix::recover_every_projected_pending_action",
    "shard_reservations::replay_projected_reservation_matrix",
];
const QUEUE: &str = "seeded_queue_and_warning_schedules";
const RECOVERY: &str = "every_modelled_history_recovers_the_state_the_live_run_held";
const ASSERTIONS: &str =
    "test_assertions::tests::fallible_assertions_report_the_first_failed_check";
const MIXED: [&str; 3] = [
    "mixed_ticket::completed_legacy_dispatch_precedes_current_pending_ticket",
    "mixed_ticket::foreign_legacy_completion_is_not_owned_by_this_run",
    "mixed_ticket::independently_valid_legacy_completion_must_match_issued_identity",
];
const WORKFLOW: &str = "seeded_strict_workflow_replay_matches_uninterrupted";
const STABILITY: &str = "dst::schedule_is_stable";

fn test_count(line: &str) -> Check<u64> {
    let fields = line
        .strip_prefix("running ")
        .and_then(|s| s.split_once(' '));
    let Some((count, unit)) = fields else {
        return Err(format!("expected a test block, got {line:?}"));
    };
    let n = number(count)?;
    if n == 0 || unit != if n == 1 { "test" } else { "tests" } {
        return Err(format!("bad test count {line:?}"));
    }
    Ok(n)
}

fn summary(line: &str, count: u64, runtime: bool, had_notice: bool) -> Check<()> {
    let prefix = format!("test result: ok. {count} passed; 0 failed; 0 ignored; 0 measured; ");
    let fields = line
        .strip_prefix(&prefix)
        .and_then(|s| s.split_once(" filtered out; finished in "))
        .and_then(|(filtered, duration)| Some((filtered, duration.strip_suffix('s')?)));
    let Some((filtered, duration)) = fields else {
        return Err(format!("missing or inconsistent test summary {line:?}"));
    };
    if number(filtered)? != if runtime { 0 } else { 8 } {
        return Err("unexpected number of filtered tests".into());
    }
    let (seconds, fraction) = duration.split_once('.').ok_or("invalid duration")?;
    if number(seconds)? < 60 && had_notice {
        return Err("test duration contradicts slow notice".into());
    }
    if fraction.len() != 2 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid duration".into());
    }
    Ok(())
}

fn record<'a>(
    line: &'a str,
    passed: &mut BTreeSet<&'a str>,
    slow: &mut BTreeSet<&'a str>,
) -> Check<()> {
    let desc = line.strip_prefix("test ").ok_or("missing test name")?;
    if let Some(name) = desc.strip_suffix(" ... ok") {
        if name.is_empty() || name.contains(char::is_whitespace) || !passed.insert(name) {
            return Err(format!("invalid or repeated test {name:?}"));
        }
        slow.remove(name);
        return Ok(());
    }
    if let Some(name) = desc.strip_suffix(" has been running for over 60 seconds")
        && !passed.contains(name)
        && slow.insert(name)
    {
        return Ok(());
    }
    Err(format!("unexpected test output {line:?}"))
}

fn block<'a>(lines: &mut impl Iterator<Item = &'a str>, runtime: bool) -> Check<&'a str> {
    let count = test_count(lines.next().ok_or("missing test block")?)?;
    let mut passed = BTreeSet::new();
    let mut slow = BTreeSet::new();
    let mut had_notice = false;
    for line in lines {
        if line.starts_with("test result:") {
            summary(line, count, runtime, had_notice)?;
            if !slow.is_empty() || u64::try_from(passed.len()) != Ok(count) {
                return Err("test records do not match the summary".into());
            }
            return seeded_test(&passed, runtime);
        }
        record(line, &mut passed, &mut slow)?;
        had_notice |= !slow.is_empty();
    }
    Err("truncated test block".into())
}

fn seeded_test<'a>(passed: &BTreeSet<&'a str>, runtime: bool) -> Check<&'a str> {
    let names: Vec<_> = passed
        .iter()
        .copied()
        .filter(|n| RUNTIME.contains(n) || *n == WORKFLOW)
        .collect();
    let [name] = names.as_slice() else {
        return Err("expected one seeded test per binary".into());
    };
    if runtime && RUNTIME.contains(name) {
        let mut required = BTreeSet::from([*name]);
        if *name == RECOVERY {
            required.insert(ASSERTIONS);
            required.extend(MIXED);
        } else {
            required.insert(STABILITY);
            if *name == QUEUE {
                required.extend(["action_queue_replays_tlc_edges", ASSERTIONS]);
            } else if *name == ADMISSION {
                required.extend(ADMISSION_CHECKS);
            }
        }
        if *passed == required {
            return Ok(name);
        }
    }
    if !runtime && *name == WORKFLOW && passed.len() == 1 {
        return Ok(name);
    }
    Err(format!("unexpected simulation {name}"))
}

pub(super) fn verify(
    text: &str,
    revision: &str,
    worker: u64,
    runtime_cases: Option<(u64, u64)>,
    workflows: Option<(u64, u64)>,
) -> Check<()> {
    if !text.ends_with('\n') || text.contains('\r') {
        return Err("truncated stdout".into());
    }
    let mut lines = text.lines().filter(|s| !s.is_empty());
    for (runtime, assignment) in [(true, runtime_cases), (false, workflows)] {
        let Some((seed, count)) = assignment else {
            continue;
        };
        let header = format!(
            "DST revision={revision} worker={worker} runtime={runtime} seed={seed} count={count}"
        );
        if lines.next() != Some(header.as_str()) {
            return Err(format!("expected {header}"));
        }
        let mut names = BTreeSet::new();
        for _ in 0..if runtime { RUNTIME.len() } else { 1 } {
            if !names.insert(block(&mut lines, runtime)?) {
                return Err("duplicate simulation block".into());
            }
        }
    }
    if lines.next().is_some() {
        return Err("trailing stdout".into());
    }
    Ok(())
}
