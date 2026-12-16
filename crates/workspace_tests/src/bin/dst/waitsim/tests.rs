use super::format::{Ratio, parse_coverage};
use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

// Default and release receipts for seed 0 on a49a5255.
const RELEASE: &str =
    "wait-sim-v1 seeds=4096 ops=52053 transitions=1064/1064 faults=11/11 digest=fa78cc5a200a19b9\n";
const GOOD: &str =
    "wait-sim-v1 seeds=128 ops=2410 transitions=1064/1064 faults=11/11 digest=a7f61b3abbccaee4\n";
const TRACE: &str = "wait-sim-v1\nrevision 0123456789abcdef0123456789abcdef01234567\nseed 73\nconfig max_ops=24 workflow=consecutive_waits policy=strict journal=fjall\nop 0 Submit\nop 1 Tick\nop 2 FireFirst\ndivergence 2 second wait resolved early\nexpected pending\nactual resolved\n";
const REQUIRED: &str = include_str!("../required.txt");

fn check(condition: bool, what: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what.to_string())
    }
}

fn artifacts(
    coverage: Option<&str>,
    trace: Option<&str>,
) -> Result<tempfile::TempDir, std::io::Error> {
    let dir = tempfile::tempdir()?;
    if let Some(text) = coverage {
        fs::write(dir.path().join(COVERAGE_FILE), text)?;
    }
    if let Some(text) = trace {
        fs::write(dir.path().join("wait-sim-failure-73.trace"), text)?;
    }
    Ok(dir)
}

fn error_of(result: Result<String, String>) -> String {
    result.err().unwrap_or_default()
}

fn with_ops(count: usize, divergence: u64) -> String {
    let mut text = String::from(
        "wait-sim-v1\nrevision abc\nseed 1\nconfig max_ops=24 workflow=consecutive_waits policy=strict journal=fjall\n",
    );
    for index in 0..count {
        text.push_str(&format!("op {index} Tick\n"));
    }
    text.push_str(&format!(
        "divergence {divergence} early\nexpected a\nactual b\n"
    ));
    text
}

#[test]
fn accepts_canonical_coverage() -> Result<(), String> {
    let coverage = parse_coverage(GOOD)?;
    check(
        (coverage.seeds, coverage.ops) == (128, 2410),
        "seeds or ops",
    )?;
    check(
        coverage.transitions
            == Ratio {
                hit: 1064,
                total: 1064,
            },
        "transitions",
    )?;
    check(coverage.faults == Ratio { hit: 11, total: 11 }, "faults")
}

#[test]
fn rejects_malformed_coverage() {
    let bad = [
        GOOD.replace("wait-sim-v1", "wait-sim-v2"),
        GOOD.replace("seeds=128", "seeds=0128"),
        GOOD.replace("seeds=128", "seeds=+128"),
        GOOD.replace("seeds=128", "seeds=-1"),
        GOOD.replace("transitions=1064/1064", "transitions=1065/1064"),
        GOOD.replace("transitions=1064/1064", "transitions=0/0"),
        GOOD.replace("faults=11/11", "faults=11/11/11"),
        GOOD.replace("digest=a7f61b3abbccaee4", "digest=0123456789ABCDEF"),
        GOOD.replace("digest=a7f61b3abbccaee4", "digest=0123456789abcde"),
        GOOD.replace("digest=a7f61b3abbccaee4", "digest=a7f61b3abbccaee4 extra"),
        GOOD.replace(" faults=11/11", " faults=11/11 "),
        GOOD.replace("ops=2410 ", "extra=1 ops=2410 "),
        GOOD.replace("seeds=128 ", "seeds=128  "),
        format!("{GOOD}{GOOD}"),
        GOOD.trim_end().to_string(),
        GOOD.replace('\n', "\r\n"),
        String::new(),
    ];
    for text in bad {
        assert!(parse_coverage(&text).is_err(), "{text:?}");
    }
}

#[test]
fn accepts_canonical_trace() -> Result<(), String> {
    let trace = parse_trace(TRACE)?;
    check(trace.seed == 73, "seed")?;
    check(trace.ops.len() == 3, "ops")?;
    check(trace.divergence.index == 2, "divergence index")?;
    check(trace.expected == "pending", "expected")?;
    check(trace.actual == "resolved", "actual")
}

#[test]
fn rejects_malformed_traces() {
    let config = "config max_ops=24 workflow=consecutive_waits policy=strict journal=fjall";
    let bad = [
        TRACE.replace("wait-sim-v1\n", "wait-sim-v2\n"),
        TRACE.replace("seed 73", "seed 073"),
        TRACE.replace("seed 73", "seed 73 "),
        TRACE.replace("op 1 Tick", "op 2 Tick"),
        TRACE.replace("op 1 Tick", "op 1 Pause"),
        TRACE.replace("op 0 Submit", "op 0 Submit Extra"),
        TRACE.replace(config, &format!("{config} extra=1")),
        TRACE.replace(config, "config max_ops=24"),
        TRACE.replace(
            "revision 0123456789abcdef0123456789abcdef01234567",
            "revision bad token",
        ),
        TRACE.replace(
            "revision 0123456789abcdef0123456789abcdef01234567",
            "revision ",
        ),
        TRACE.replace("divergence 2 second wait resolved early\n", ""),
        TRACE.replace("divergence 2 second wait resolved early", "divergence 2"),
        TRACE.replace("divergence 2", "divergence x"),
        TRACE.replace("expected pending\n", ""),
        TRACE.replace("expected pending", "expected "),
        TRACE.replace("actual resolved\n", ""),
        TRACE.replace("actual resolved", "actual resolved\r"),
        format!("{TRACE}junk\n"),
        format!("{TRACE}\n"),
        TRACE.trim_end().to_string(),
        TRACE.replace("max_ops=24", "max_ops=36"),
    ];
    for text in bad {
        assert!(parse_trace(&text).is_err(), "{text:?}");
    }
}

#[test]
fn trace_includes_the_failed_operation_even_during_recovery() {
    // Assertions stay exact; the test returns nothing so a failure may panic.
    for (count, last) in [(1, 0), (24, 23), (25, 24), (36, 35)] {
        let parsed = parse_trace(&with_ops(count, last));
        assert_eq!(parsed.as_ref().map(|trace| trace.ops.len()), Ok(count));
        assert_eq!(parsed.map(|trace| trace.divergence.index), Ok(last));
    }
    // Older traces can include operations after the first divergence.
    let early = parse_trace(&with_ops(24, 0)).map(|trace| trace.divergence.index);
    assert_eq!(early, Ok(0));
    for (count, index) in [(0, 0), (1, 1), (36, 36), (36, u64::MAX), (37, 0)] {
        assert!(
            parse_trace(&with_ops(count, index)).is_err(),
            "{count}/{index}"
        );
    }
}

#[test]
fn show_names_the_first_divergence_and_both_values() -> Result<(), String> {
    let out = show(&parse_trace(TRACE)?);
    for needle in [
        "seed: 73",
        "op 2 FireFirst",
        "first divergence: index 2: second wait resolved early",
        "expected: pending",
        "actual: resolved",
    ] {
        check(out.contains(needle), needle)?;
    }
    Ok(())
}

#[test]
fn validate_dir_accepts_complete_deep_coverage() -> TestResult {
    let dir = artifacts(Some(GOOD), None)?;
    let line = validate_dir(dir.path(), 128)?;
    check(line == GOOD.trim_end_matches('\n'), "coverage line")?;
    Ok(())
}

#[test]
fn validate_dir_rejects_missing_coverage() -> TestResult {
    let dir = artifacts(None, None)?;
    check(
        error_of(validate_dir(dir.path(), 128)).contains("missing"),
        "missing",
    )?;
    Ok(())
}

#[test]
fn validate_dir_rejects_short_coverage() -> TestResult {
    let dir = artifacts(Some(&GOOD.replace("seeds=128", "seeds=127")), None)?;
    let error = error_of(validate_dir(dir.path(), 128));
    check(error.contains("covered 127 seeds, expected 128"), &error)?;
    let dir = artifacts(Some(GOOD), None)?;
    let error = error_of(validate_dir(dir.path(), 129));
    check(error.contains("expected 129"), &error)?;
    Ok(())
}

#[test]
fn validate_dir_caps_expected_seeds_at_4096() -> TestResult {
    let dir = artifacts(Some(RELEASE), None)?;
    validate_dir(dir.path(), 5000)?;
    let dir = artifacts(Some(&RELEASE.replace("seeds=4096", "seeds=5000")), None)?;
    check(
        validate_dir(dir.path(), 5000).is_err(),
        "accepted 5000 seeds",
    )?;
    Ok(())
}

#[test]
fn validate_dir_requires_full_transitions_and_faults_at_128_seeds() -> TestResult {
    let short_transitions = GOOD.replace("1064/1064", "1063/1064");
    let dir = artifacts(Some(&short_transitions), None)?;
    let error = error_of(validate_dir(dir.path(), 128));
    check(error.contains("transitions coverage 1063/1064"), &error)?;
    let short_faults = GOOD.replace("11/11", "10/11");
    let dir = artifacts(Some(&short_faults), None)?;
    let error = error_of(validate_dir(dir.path(), 128));
    check(error.contains("faults coverage 10/11"), &error)?;
    Ok(())
}

#[test]
fn validate_dir_rejects_changed_model_totals() -> TestResult {
    for (record, message) in [
        (GOOD.replace("1064/1064", "12/12"), "transitions total 12"),
        (GOOD.replace("11/11", "5/5"), "faults total 5"),
        (
            GOOD.replace("1064/1064", "1065/1065"),
            "transitions total 1065",
        ),
        (GOOD.replace("11/11", "12/12"), "faults total 12"),
    ] {
        for seeds in [1, 128] {
            let record = record.replace("seeds=128", &format!("seeds={seeds}"));
            let dir = artifacts(Some(&record), None)?;
            let error = error_of(validate_dir(dir.path(), seeds));
            check(error.contains(message), &error)?;
        }
    }
    Ok(())
}

#[test]
fn short_campaigns_may_partially_cover_the_same_model() -> TestResult {
    for (seeds, ops, edges, faults) in [(1, 17, 15, 2), (127, 2390, 1063, 10)] {
        let record = format!(
            "wait-sim-v1 seeds={seeds} ops={ops} transitions={edges}/1064 faults={faults}/11 digest=0123456789abcdef\n"
        );
        let dir = artifacts(Some(&record), None)?;
        validate_dir(dir.path(), seeds)?;
    }
    Ok(())
}

#[test]
fn validate_dir_rejects_a_run_with_no_operations() -> TestResult {
    let dir = artifacts(Some(&GOOD.replace("ops=2410", "ops=0")), None)?;
    let error = error_of(validate_dir(dir.path(), 128));
    check(error.contains("no operations"), &error)?;
    Ok(())
}

#[test]
fn validate_dir_reports_a_failure_trace_by_seed_and_divergence() -> TestResult {
    let dir = artifacts(Some(GOOD), Some(TRACE))?;
    let error = error_of(validate_dir(dir.path(), 128));
    check(error.contains("seed 73"), &error)?;
    check(error.contains("divergence index 2"), &error)?;
    let dir = artifacts(Some(GOOD), Some("garbage\n"))?;
    let error = error_of(validate_dir(dir.path(), 128));
    check(error.contains("not a valid"), &error)?;
    Ok(())
}

#[test]
fn failing_group_preserves_replay_and_reports_its_directory() -> TestResult {
    let root = tempfile::tempdir_in(".")?;
    let base = root.path().file_name().ok_or("missing directory name")?;
    let parent = Path::new(base).join("campaigns");
    check(parent.is_relative(), "test requires a relative path")?;
    let result = run_in_artifacts(&parent, 128, |path| {
        check(Path::new(path).is_absolute(), "relative harness path")?;
        fs::write(Path::new(path).join("wait-sim-failure-73.trace"), TRACE)
            .map_err(|e| e.to_string())?;
        Err("cargo test failed".to_string())
    });
    let error = result.err().ok_or("failed test group accepted")?;
    let dir = error
        .strip_prefix("cargo test failed\nwait-sim artifacts retained at ")
        .ok_or("missing original error or artifact path")?;
    let dir = Path::new(dir);
    check(
        dir.parent() == Some(std::path::absolute(&parent)?.as_path()),
        "wrong artifact parent",
    )?;
    let trace = dir.join("wait-sim-failure-73.trace");
    check(fs::read_to_string(&trace)? == TRACE, "trace changed")?;
    check(show_file(&trace)?.contains("seed: 73"), "unreadable trace")?;
    Ok(())
}

#[test]
fn failed_validation_survives_a_clean_retry_in_the_same_parent() -> TestResult {
    let parent = tempfile::tempdir()?;
    let log = NAMES
        .iter()
        .map(|name| format!("test {name} ... ok\n"))
        .collect::<String>();
    let invalid = GOOD.replace("seeds=128", "seeds=127");
    let run = |coverage: &str| {
        run_in_artifacts(parent.path(), 128, |path| {
            fs::write(Path::new(path).join(COVERAGE_FILE), coverage).map_err(|e| e.to_string())?;
            Ok(log.clone())
        })
    };
    let error = run(&invalid).err().ok_or("invalid coverage accepted")?;
    check(error.contains("covered 127 seeds, expected 128"), &error)?;
    let (_, retained) = error
        .split_once("\nwait-sim artifacts retained at ")
        .ok_or("missing artifact path")?;
    let success = run(GOOD)?;
    check(success.coverage == GOOD.trim_end(), "stale coverage")?;
    check(
        fs::read_to_string(Path::new(retained).join(COVERAGE_FILE))? == invalid,
        "failed evidence lost",
    )?;
    let mut entries = fs::read_dir(parent.path())?;
    let only = entries.next().transpose()?.ok_or("lost prior artifacts")?;
    check(
        only.path() == Path::new(retained),
        "wrong retained directory",
    )?;
    check(
        entries.next().transpose()?.is_none(),
        "retry left artifacts",
    )?;
    Ok(())
}

#[test]
fn campaign_names_are_required_by_the_manifest() -> TestResult {
    check(NAMES.len() == 11, "eleven wait-sim names")?;
    for name in NAMES.iter().chain([&REPLAY_NAME]) {
        check(REQUIRED.lines().any(|line| line == *name), name)?;
    }
    Ok(())
}
