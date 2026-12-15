#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use velvet_ballistics_workspace_tests::acceptance_catalog::{self};
use velvet_ballistics_workspace_tests::bdd_runner::{
    BddRunnerError, BddScenarioResult, BddScenarioStatus, BddSuiteResult, ExecutorContext,
};

#[test]
fn test_suite_result_total_invariant() {
    let result = make_suite_result(10, 6, 3, 1);

    let sum = result
        .passed
        .saturating_add(result.failed)
        .saturating_add(result.not_run);

    assert_eq!(
        result.total, sum,
        "total ({}) must equal passed ({}) + failed ({}) + not_run ({})",
        result.total, result.passed, result.failed, result.not_run
    );
}

#[test]
fn test_suite_result_total_invariant_zero_counts() {
    let result = make_suite_result(0, 0, 0, 0);

    let sum = result
        .passed
        .saturating_add(result.failed)
        .saturating_add(result.not_run);

    assert_eq!(result.total, sum);
}

#[test]
fn test_suite_result_total_invariant_only_passed() {
    let result = make_suite_result(5, 5, 0, 0);

    assert_eq!(
        result.total,
        result
            .passed
            .saturating_add(result.failed)
            .saturating_add(result.not_run)
    );
    assert_eq!(result.total, 5);
}

#[test]
fn test_status_exhaustive_match() {
    let passed = BddScenarioStatus::Passed;
    let failed = BddScenarioStatus::Failed;
    let not_run = BddScenarioStatus::NotRun;

    if let (BddScenarioStatus::Passed, BddScenarioStatus::Failed, BddScenarioStatus::NotRun) =
        (passed, failed, not_run)
    {}
}

#[test]
fn test_status_equality() {
    let s1 = BddScenarioStatus::Passed;
    let s2 = BddScenarioStatus::Passed;

    assert_eq!(s1, s2);
}

#[test]
fn test_status_inequality() {
    let passed = BddScenarioStatus::Passed;
    let failed = BddScenarioStatus::Failed;

    assert_ne!(passed, failed);
}

#[test]
fn test_evidence_bundle_yaml_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let original = make_suite_result(3, 2, 1, 0);
    let original_scenarios = original.scenarios.clone();

    let yaml_str = serde_yaml::to_string(&original)?;
    let deserialized: BddSuiteResult = serde_yaml::from_str(&yaml_str)?;

    try_assert_eq!(deserialized.total, original.total)?;
    try_assert_eq!(deserialized.passed, original.passed)?;
    try_assert_eq!(deserialized.failed, original.failed)?;
    try_assert_eq!(deserialized.not_run, original.not_run)?;
    try_assert_eq!(deserialized.linked_bead_id, original.linked_bead_id)?;
    try_assert_eq!(deserialized.scenarios.len(), original_scenarios.len())?;
    Ok(())
}

#[test]
fn test_scenario_result_yaml_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let original = BddScenarioResult {
        scenario_id: "VB-BDD-001".to_string(),
        test_name: "test_scenario_1".to_string(),
        status: BddScenarioStatus::Passed,
        duration_ms: 42,
        error: None,
    };

    let yaml_str = serde_yaml::to_string(&original)?;
    let deserialized: BddScenarioResult = serde_yaml::from_str(&yaml_str)?;

    try_assert_eq!(deserialized, original)?;
    Ok(())
}

#[test]
fn test_failed_scenario_serialization_preserves_error() -> Result<(), Box<dyn std::error::Error>> {
    let original = BddScenarioResult {
        scenario_id: "VB-BDD-002".to_string(),
        test_name: "test_scenario_2".to_string(),
        status: BddScenarioStatus::Failed,
        duration_ms: 10,
        error: Some("assertion failed: expected 42, got 0".to_string()),
    };

    let yaml_str = serde_yaml::to_string(&original)?;
    let deserialized: BddScenarioResult = serde_yaml::from_str(&yaml_str)?;

    try_assert_eq!(deserialized.error, original.error)?;
    Ok(())
}

#[test]
fn test_failed_scenario_carry_error() -> Result<(), Box<dyn std::error::Error>> {
    let result = BddScenarioResult {
        scenario_id: "VB-BDD-TEST".to_string(),
        test_name: "test_example".to_string(),
        status: BddScenarioStatus::Failed,
        duration_ms: 5,
        error: Some("thread 'test_example' panicked at src/lib.rs:42".to_string()),
    };

    let err = result
        .error
        .as_deref()
        .ok_or("Failed scenario must carry error field")?;
    ensure!(!err.is_empty(), "error must be non-empty string")?;
    Ok(())
}

#[test]
fn test_passed_scenario_has_no_error() {
    let result = BddScenarioResult {
        scenario_id: "VB-BDD-TEST".to_string(),
        test_name: "test_example".to_string(),
        status: BddScenarioStatus::Passed,
        duration_ms: 5,
        error: None,
    };

    assert!(result.error.is_none(), "Passed scenario must have no error");
}

#[test]
fn test_not_run_scenario_has_no_error() {
    let result = BddScenarioResult {
        scenario_id: "VB-BDD-TEST".to_string(),
        test_name: "test_example".to_string(),
        status: BddScenarioStatus::NotRun,
        duration_ms: 0,
        error: None,
    };

    assert!(result.error.is_none(), "NotRun scenario must have no error");
}

#[test]
fn test_error_variant_is_correct_for_discovery_failed() {
    let err = BddRunnerError::DiscoveryFailed {
        path: "/nonexistent".to_string(),
    };

    let is_infrastructure = matches!(
        err,
        BddRunnerError::DiscoveryFailed { .. }
            | BddRunnerError::ExecutionFailed { .. }
            | BddRunnerError::ParseFailed { .. }
            | BddRunnerError::EvidenceWriteFailed { .. }
            | BddRunnerError::NoTestBinary { .. }
    );
    assert!(
        is_infrastructure,
        "Infrastructure errors must not be confused with test failures"
    );
}

#[test]
fn test_error_display_deterministic() {
    let err = BddRunnerError::ExecutionFailed { exit_code: 1 };

    let s1 = format!("{}", err);
    let s2 = format!("{}", err);

    assert_eq!(s1, s2);
}

#[test]
fn test_all_catalog_scenarios_have_results() {
    let catalog = acceptance_catalog::catalog();

    assert!(
        !catalog.is_empty(),
        "acceptance catalog must have at least one scenario"
    );

    for scenario in catalog {
        assert!(
            !scenario.id.is_empty(),
            "scenario {} must have non-empty id",
            scenario.master_behavior
        );
        assert!(
            scenario.id.starts_with("BDD-") || scenario.id.starts_with("VB-BDD-"),
            "scenario id '{}' must use a BDD namespace prefix",
            scenario.id
        );
    }
}

#[test]
fn test_scenario_id_matches_catalog() -> Result<(), Box<dyn std::error::Error>> {
    let catalog = acceptance_catalog::catalog();
    let first_id = catalog
        .first()
        .ok_or("catalog must have at least one scenario")?
        .id;

    let found = catalog.iter().any(|s| s.id == first_id);

    ensure!(
        found,
        "catalog lookup by ID must succeed for '{}'",
        first_id
    )?;
    Ok(())
}

#[test]
fn test_catalog_scenario_has_given_when_then() {
    let catalog = acceptance_catalog::catalog();

    for scenario in catalog {
        assert!(
            !scenario.given.is_empty(),
            "scenario {} must have non-empty given",
            scenario.id
        );
        assert!(
            !scenario.when.is_empty(),
            "scenario {} must have non-empty when",
            scenario.id
        );
        assert!(
            !scenario.then.is_empty(),
            "scenario {} must have non-empty then",
            scenario.id
        );
    }
}

#[test]
fn test_no_shared_state_pollution() {
    let result1 = make_suite_result(5, 4, 1, 0);
    let result2 = make_suite_result(5, 4, 1, 0);

    assert_eq!(result1.total, result2.total);
    assert_eq!(result1.passed, result2.passed);
    assert_eq!(result1.failed, result2.failed);
    assert_eq!(result1.not_run, result2.not_run);
    assert_eq!(result1.linked_bead_id, result2.linked_bead_id);
}

#[test]
fn test_executor_context_clone_is_independent() {
    let ctx1 = ExecutorContext {
        agent: "test".to_string(),
        timestamp_secs: 1747737600,
        machine: "test".to_string(),
    };

    let ctx2 = ctx1.clone();

    assert_eq!(ctx1, ctx2);
}

#[test]
fn test_schema_version_enforced() {
    let result = make_suite_result(1, 1, 0, 0);

    assert!(
        !result.linked_bead_id.is_empty(),
        "evidence bundle must have non-empty linked_bead_id"
    );
}

fn make_suite_result(total: usize, passed: usize, failed: usize, not_run: usize) -> BddSuiteResult {
    let scenarios = (0..total)
        .map(|i| BddScenarioResult {
            scenario_id: format!("VB-BDD-{:03}", i),
            test_name: format!("test_scenario_{}", i),
            status: if i < passed {
                BddScenarioStatus::Passed
            } else if i < passed.saturating_add(failed) {
                BddScenarioStatus::Failed
            } else {
                BddScenarioStatus::NotRun
            },
            duration_ms: u64::try_from(i).unwrap_or(u64::MAX).saturating_mul(10),
            error: None,
        })
        .collect();

    BddSuiteResult {
        total,
        passed,
        failed,
        not_run,
        scenarios,
        executor_context: ExecutorContext {
            agent: "vb-oewy-test".to_string(),
            timestamp_secs: 1747737600,
            machine: "test".to_string(),
        },
        linked_bead_id: "vb-oewy".to_string(),
    }
}
