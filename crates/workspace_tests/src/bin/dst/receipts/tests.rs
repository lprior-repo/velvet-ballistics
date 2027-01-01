use super::*;

const REV: &str = "123456789abcdef0123456789abcdef012345678";
const STRICT: &str = "seeded_strict_workflow_replay_matches_uninterrupted";
const QUEUE: &str = "seeded_queue_and_warning_schedules";
const ADMIT: &str = "seeded_aggregate_admission_history";
const TIMER: &str = "virtual_time_matches_insertion_order_log";

fn runtime_log(worker: u64, seed: u64, count: u64) -> String {
    let mut output =
        format!("DST revision={REV} worker={worker} runtime=true seed={seed} count={count}\n");
    for name in [QUEUE, TIMER, ADMIT] {
        let (size, extra) = if name == ADMIT {
            (
                8,
                "test incident_limit_refuses_overcommit_and_shrink_until_release ... ok\n\
             test refused_admission_header_never_publishes_submission ... ok\n\
             test rejected_submission_releases_only_its_own_charge ... ok\n\
             test cold_recovery::cold_recovery_refusals_preserve_ticket_and_release_budget ... ok\n\
             test shard_reservations::recovery_matrix::recover_every_projected_pending_action ... ok\n\
             test shard_reservations::replay_projected_reservation_matrix ... ok\n",
            )
        } else if name == QUEUE {
            (
                4,
                "test action_queue_replays_tlc_edges ... ok\n\
                 test test_assertions::tests::fallible_assertions_report_the_first_failed_check ... ok\n",
            )
        } else {
            (2, "")
        };
        output.push_str(&format!(
            "\nrunning {size} tests\n{extra}test dst::schedule_is_stable ... ok\ntest {name} ... ok\n\n\
             test result: ok. {size} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n"
        ));
    }
    output.push_str(
        "running 5 tests\n\
         test mixed_ticket::completed_legacy_dispatch_precedes_current_pending_ticket ... ok\n\
         test mixed_ticket::foreign_legacy_completion_is_not_owned_by_this_run ... ok\n\
         test mixed_ticket::independently_valid_legacy_completion_must_match_issued_identity ... ok\n\
         test test_assertions::tests::fallible_assertions_report_the_first_failed_check ... ok\n\
         test every_modelled_history_recovers_the_state_the_live_run_held ... ok\n\
         test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n",
    );
    output
}

fn workflow_log() -> String {
    format!(
        "DST revision={REV} worker=0 runtime=false seed=73 count=1\n\n\
             running 1 test\ntest {STRICT} has been running for over 60 seconds\n\
             test {STRICT} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; \
             0 measured; 8 filtered out; finished in 61.20s\n\n"
    )
}

#[test]
fn individual_and_combined_streams() -> Check<()> {
    let left = runtime_log(0, 9, 2);
    let right = workflow_log();
    transcript::verify(&left, REV, 0, Some((9, 2)), None)?;
    transcript::verify(&right, REV, 0, None, Some((73, 1)))?;
    transcript::verify(&(left + &right), REV, 0, Some((9, 2)), Some((73, 1)))
}

#[test]
fn rejects_corrupt_transcripts() {
    let left = runtime_log(0, 9, 2);
    let right = workflow_log();
    let valid = format!("{left}{right}");
    for bad in [
        left.clone(),
        right.clone(),
        format!("{right}{left}"),
        format!("{valid}{right}"),
        valid.replace(REV, "unavailable"),
        valid.replace(REV, &format!("{REV}-dirty")),
        valid.replace("seed=73", "seed=72"),
        valid.replace("count=2", "count=02"),
        valid.replace("worker=0", "worker=1"),
        valid.replace(QUEUE, TIMER),
        valid.replace("action_queue_replays_tlc_edges", "other"),
        valid.replace("mixed_ticket::", "unrelated::"),
        valid.replace("8 filtered", "3 filtered"),
        valid.replace("running 5 tests", "running 4 tests"),
        valid.replace(QUEUE, &format!("{QUEUE}_alias")),
        valid.replace(ADMIT, STRICT),
        valid.replace("dst::schedule_is_stable", "other"),
        valid.replace(ADMIT, "dst::schedule_is_stable"),
        valid.replace("0 failed", "1 failed"),
        valid.replace("0 ignored", "1 ignored"),
        valid.replace("0 filtered", "2 filtered"),
        valid.replace("2 passed", "1 passed"),
        valid.replace("2 tests", "0 tests"),
        valid.replace(" ... ok", " ... ignored"),
        valid.replace("61.20s", "NaNs"),
        valid.replace("61.20s", "59.99s"),
        valid.replace('\n', "\r\n"),
        valid.replace("61.20s", "1e2s"),
        valid.replace("8 filtered", "4 filtered"),
        valid.replace(
            "refused_admission_header_never_publishes_submission",
            "substitute",
        ),
        valid.replace("test result: ok. 1", "test result: FAILED. 1"),
        valid.replace(
            "test seeded_strict_workflow_replay_matches_uninterrupted has",
            "test unknown has",
        ),
        valid.trim_end().to_string(),
        format!("{valid}error: late failure\n"),
    ] {
        assert_ne!(bad, valid);
        assert!(
            transcript::verify(&bad, REV, 0, Some((9, 2)), Some((73, 1))).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn files_cover_wrapped_and_sparse_streams() -> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let dir = folder.path();
    let plan = seedplan::make_plan(4, u64::MAX, 2, 73, 1)?;
    let reject = |expected: &Plan, defect: &str| -> Check<()> {
        if verify(dir, REV, expected).is_ok() {
            return Err(format!("accepted {defect}"));
        }
        Ok(())
    };
    fs::write(dir.join("revision"), format!("{REV}\n"))?;
    fs::write(dir.join("plan.json"), format!("{}\n", plan.to_json()?))?;
    fs::write(
        dir.join("0.stdout"),
        runtime_log(0, u64::MAX, 1) + &workflow_log(),
    )?;
    fs::write(dir.join("0.status"), "0\n")?;
    reject(&plan, "missing worker")?;
    fs::write(dir.join("1.stdout"), runtime_log(1, 0, 1))?;
    reject(&plan, "missing status")?;
    fs::write(dir.join("1.status"), "1\n")?;
    reject(&plan, "unsuccessful worker")?;
    fs::write(dir.join("1.status"), "0\n")?;
    verify(dir, REV, &plan)?;
    reject(
        &seedplan::make_plan(3, u64::MAX, 2, 73, 1)?,
        "different plan",
    )?;
    fs::create_dir(dir.join("0.stderr"))?;
    reject(&plan, "directory in place of stderr")?;
    fs::remove_dir(dir.join("0.stderr"))?;
    fs::write(dir.join("2.status"), "0\n")?;
    reject(&plan, "inactive worker")?;
    fs::remove_file(dir.join("2.status"))?;
    fs::write(dir.join("1.stdout"), runtime_log(0, u64::MAX, 1))?;
    reject(&plan, "repeated worker")?;
    Ok(())
}

fn refused(result: Check<()>, what: &str) -> Check<()> {
    match result {
        Ok(()) => Err(format!("accepted {what}")),
        Err(_) => Ok(()),
    }
}

#[test]
fn rejects_unclean_mismatched_and_overlapping_campaign_files()
-> Result<(), Box<dyn std::error::Error>> {
    let folder = tempfile::tempdir()?;
    let dir = folder.path();
    let plan = seedplan::make_plan(2, 0, 2, 73, 1)?;
    let manifest = format!("{}\n", plan.to_json()?);
    fs::write(dir.join("revision"), format!("{REV}\n"))?;
    fs::write(dir.join("plan.json"), &manifest)?;
    fs::write(dir.join("0.stdout"), runtime_log(0, 0, 1) + &workflow_log())?;
    fs::write(dir.join("0.status"), "0\n")?;
    fs::write(dir.join("1.stdout"), runtime_log(1, 1, 1))?;
    fs::write(dir.join("1.status"), "0\n")?;
    verify(dir, REV, &plan)?;
    let dirty = format!("{REV}-dirty");
    let unknown = format!("{REV}-unknown");
    for revision in ["unavailable", dirty.as_str(), unknown.as_str()] {
        refused(verify(dir, revision, &plan), revision)?;
    }
    fs::write(
        dir.join("revision"),
        "fedcba9876543210fedcba9876543210fedcba98\n",
    )?;
    refused(
        verify(dir, REV, &plan),
        "a revision file for another commit",
    )?;
    fs::write(dir.join("revision"), format!("{REV}-dirty\n"))?;
    refused(verify(dir, REV, &plan), "a dirty revision file")?;
    fs::write(dir.join("revision"), format!("{REV}\n"))?;
    let overlapping = manifest.replacen(
        r#""worker":1,"offset":"1""#,
        r#""worker":1,"offset":"0""#,
        1,
    );
    if overlapping == manifest {
        return Err("overlap mutation did not apply".into());
    }
    fs::write(dir.join("plan.json"), overlapping)?;
    refused(verify(dir, REV, &plan), "overlapping seed ranges")?;
    fs::write(dir.join("plan.json"), &manifest)?;
    verify(dir, REV, &plan)?;
    Ok(())
}
