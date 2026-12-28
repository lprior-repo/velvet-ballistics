#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::acceptance_catalog::{
    CatalogValidationError, Scenario, catalog, validate_catalog,
};

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const VB_KYYF_TRACEABILITY_PATH: &str = ".evidence/vb-kyyf/acceptance-catalog-traceability.md";
const VB_KYYF_PROOF_OBLIGATIONS_PATH: &str = ".beads/vb-kyyf/proof-obligations.planned.jsonl";
const VB_NJJU_SCENARIO_ROWS: &[&str] = &[
    "BDD-NJJU-001",
    "BDD-NJJU-002",
    "BDD-NJJU-003",
    "BDD-NJJU-004",
];

const REQUIRED_BEHAVIOR_ROWS: &[(&str, &str)] = &[
    (
        "validation gates reject malformed workflow parts",
        "VB-BDD-CATALOG-002",
    ),
    (
        "YAML strict admission emits accepted artifacts before execution",
        "VB-BDD-CATALOG-003",
    ),
    (
        "runtime direct API exposes submit, inspect, cancel, trace, and shutdown",
        "VB-BDD-CATALOG-004",
    ),
    (
        "binary IPC rejects malformed frames before payload allocation",
        "VB-BDD-CATALOG-005",
    ),
    (
        "storage recovery preserves journal evidence and rejects corrupt records",
        "VB-BDD-CATALOG-006",
    ),
    (
        "codegen residue stays quarantined outside active workspace scope",
        "VB-BDD-CATALOG-007",
    ),
    (
        "capability admission fails closed for missing action grants",
        "VB-BDD-CATALOG-008",
    ),
    (
        "resource bounds and hot-path budgets fail before unbounded allocation",
        "VB-BDD-CATALOG-009",
    ),
    (
        "test evidence must be executable and assertion-strong",
        "VB-BDD-CATALOG-010",
    ),
];

fn valid_bad_scenario(id: &'static str) -> Scenario {
    Scenario {
        id,
        master_behavior: "bad catalog fixture",
        given: "a catalog row",
        when: "the catalog gate validates it",
        then: "the exact validation error is returned",
        public_surface: "workspace test boundary",
        fixture: "isolated bad catalog fixture",
        expected_outcome: Some("rejected"),
        expected_error: None,
        durability_profile: "none",
        related_bead: "vb-hxm0",
        executable_evidence_target: Some(
            "crates/workspace_tests/tests/vb_hxm0_acceptance_catalog.rs",
        ),
        deferred_follow_up_bead: None,
    }
}

#[test]
fn test_catalog_lists_every_master_doc_behavior_by_scenario_id() -> io::Result<()> {
    let scenarios = catalog();

    write_vb_kyyf_traceability(scenarios)?;
    let evidence = fs::metadata(workspace_root()?.join(VB_KYYF_TRACEABILITY_PATH))?;
    assert_master_catalog(scenarios, evidence.len());
    assert_bdd_kyyf_007_catalog_target_matches_planned_po_007(scenarios)?;
    assert_vb_njju_catalog_rows_are_public_and_executable(scenarios);
    Ok(())
}

fn assert_master_catalog(scenarios: &[Scenario], evidence_bytes: u64) {
    assert_eq!(validate_catalog(scenarios), Ok(()));
    let actual_behavior_rows: Vec<(&str, &str)> = scenarios
        .iter()
        .filter(|scenario| scenario.id.starts_with("VB-BDD-CATALOG-"))
        .map(|scenario| (scenario.master_behavior, scenario.id))
        .collect();
    assert_eq!(actual_behavior_rows, REQUIRED_BEHAVIOR_ROWS);
    assert!(evidence_bytes > 0);
}

fn assert_vb_njju_catalog_rows_are_public_and_executable(scenarios: &[Scenario]) {
    let actual_rows: Vec<&Scenario> = scenarios
        .iter()
        .filter(|scenario| scenario.related_bead == "vb-njju")
        .collect();
    let actual_ids: Vec<&str> = actual_rows.iter().map(|scenario| scenario.id).collect();

    assert_eq!(actual_ids, VB_NJJU_SCENARIO_ROWS);
    for scenario in actual_rows {
        assert!(!scenario.given.is_empty());
        assert!(!scenario.when.is_empty());
        assert!(!scenario.then.is_empty());
        assert!(
            scenario.public_surface.contains("public") || scenario.public_surface.contains("Moon")
        );
        assert!(scenario.fixture.contains("isolated vb-njju"));
        assert_eq!(scenario.deferred_follow_up_bead, None);
        assert!(
            scenario
                .executable_evidence_target
                .is_some_and(|target| target.starts_with("crates/"))
        );
    }
}

fn assert_bdd_kyyf_007_catalog_target_matches_planned_po_007(
    scenarios: &[Scenario],
) -> io::Result<()> {
    let actual_target = scenarios
        .iter()
        .find(|scenario| scenario.id == "BDD-KYYF-007" && scenario.related_bead == "vb-kyyf")
        .and_then(|scenario| scenario.executable_evidence_target);
    // Source archives omit the tracker. Keep the public contract checked in
    // and detect drift against the plan whenever the checkout contains it.
    let fixture = include_str!("fixtures/acceptance-traceability.json").trim();
    let path = workspace_root()?.join(VB_KYYF_PROOF_OBLIGATIONS_PATH);
    if path.try_exists()? {
        let planned = fs::read_to_string(path)?;
        let mut matching_line = None;
        for line in planned.lines().filter(|line| !line.trim().is_empty()) {
            let row: serde_json::Value = serde_json::from_str(line)?;
            if row.get("id").and_then(serde_json::Value::as_str) != Some("PO-007") {
                continue;
            }
            if matching_line.is_some() {
                return Err(io::Error::other("duplicate PO-007 in the tracked plan"));
            }
            matching_line = Some(line.trim());
        }
        if matching_line != Some(fixture) {
            return Err(io::Error::other(
                "PO-007 fixture differs from the tracked plan",
            ));
        }
    }
    let obligation: serde_json::Value = serde_json::from_str(fixture)?;
    assert_catalog_contract(actual_target, &obligation);
    Ok(())
}

fn assert_catalog_contract(actual_target: Option<&str>, obligation: &serde_json::Value) {
    assert_eq!(actual_target, Some(VB_KYYF_TRACEABILITY_PATH));
    assert_eq!(
        obligation.get("id").and_then(serde_json::Value::as_str),
        Some("PO-007")
    );
    assert_eq!(
        obligation
            .get("requirement_id")
            .and_then(serde_json::Value::as_str),
        Some("BDD-KYYF-007")
    );
    assert!(
        obligation
            .get("expected_evidence")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|text| text.contains(VB_KYYF_TRACEABILITY_PATH))
    );
}

fn write_vb_kyyf_traceability(scenarios: &[Scenario]) -> io::Result<()> {
    let root = workspace_root()?;
    let target = root.join(VB_KYYF_TRACEABILITY_PATH);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut report = String::from("# vb-kyyf acceptance catalog traceability\n\n");
    report.push_str("Catalog evidence for PO-007 / BDD-KYYF-007.\n\n");
    report.push_str(
        "| Scenario id | Given | When | Then | Public surface | Evidence path | Traceability |\n",
    );
    report.push_str("|---|---|---|---|---|---|---|\n");

    for scenario in scenarios
        .iter()
        .copied()
        .filter(|scenario| scenario.related_bead == "vb-kyyf")
    {
        if let Some(evidence_path) = scenario.executable_evidence_target {
            report.push_str("| ");
            report.push_str(scenario.id);
            report.push_str(" | ");
            report.push_str(scenario.given);
            report.push_str(" | ");
            report.push_str(scenario.when);
            report.push_str(" | ");
            report.push_str(scenario.then);
            report.push_str(" | ");
            report.push_str(scenario.public_surface);
            report.push_str(" | ");
            report.push_str(evidence_path);
            report.push_str(" | bead vb-kyyf / ");
            report.push_str(obligation_for_scenario(scenario.id));
            report.push_str(" / ");
            report.push_str(scenario.master_behavior);
            report.push_str(" |\n");
        }
    }

    fs::write(target, report)
}

fn workspace_root() -> io::Result<PathBuf> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates_dir = manifest_dir
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "workspace_tests parent missing"))?;
    crates_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "workspace root parent missing"))
}

fn obligation_for_scenario(scenario_id: &str) -> &'static str {
    match scenario_id {
        "BDD-KYYF-001" => "PO-001",
        "BDD-KYYF-002" => "PO-002",
        "BDD-KYYF-003" => "PO-003",
        "BDD-KYYF-004" => "PO-004",
        "BDD-KYYF-007" => "PO-007",
        _ => "not-planned-for-vb-kyyf",
    }
}

#[test]
fn every_catalog_row_that_names_a_test_names_a_file_that_exists() -> io::Result<()> {
    let root = workspace_root()?;
    let missing: Vec<(&str, &str)> = catalog()
        .iter()
        .filter_map(|row| {
            row.executable_evidence_target
                .map(|target| (row.id, target))
        })
        .filter(|(_, target)| !target.starts_with(".evidence/") && !root.join(target).is_file())
        .collect();
    assert_eq!(missing, Vec::<(&str, &str)>::new());
    Ok(())
}

#[test]
fn test_catalog_maps_existing_tests_to_covered_scenarios() {
    let scenarios = catalog();

    let executable_targets: Vec<&str> = scenarios
        .iter()
        .filter_map(|scenario| scenario.executable_evidence_target)
        .collect();
    let executable_test_targets: Vec<&str> = executable_targets
        .iter()
        .copied()
        .filter(|target| target.starts_with("crates/workspace_tests/tests/"))
        .collect();
    let executable_evidence_targets: Vec<&str> = executable_targets
        .iter()
        .copied()
        .filter(|target| target.starts_with(".evidence/"))
        .collect();
    let follow_up_beads: Vec<&str> = scenarios
        .iter()
        .filter_map(|scenario| scenario.deferred_follow_up_bead)
        .collect();

    assert_eq!(executable_test_targets.len(), 10);
    assert_eq!(executable_evidence_targets.len(), 5);
    assert_eq!(executable_targets.len(), 15);
    assert_eq!(follow_up_beads.len(), 3);
    assert_eq!(
        executable_test_targets,
        vec![
            "crates/workspace_tests/tests/vb_njju_mutation_fuzz_property_closure.rs",
            "crates/workspace_tests/tests/vb_njju_mutation_fuzz_property_closure.rs",
            "crates/workspace_tests/tests/vb_njju_mutation_fuzz_property_closure.rs",
            "crates/workspace_tests/tests/vb_njju_mutation_fuzz_property_closure.rs",
            "crates/workspace_tests/tests/vb_test_validate_policy_enforce_behavior.rs",
            "crates/workspace_tests/tests/vb_core_yaml_e2e_chain_contract.rs",
            "crates/workspace_tests/tests/vb_vt2f_direct_runtime_api_acceptance.rs",
            "crates/workspace_tests/tests/vb_ssei_verification_admission_acceptance.rs",
            "crates/workspace_tests/tests/vb_qi37_2_4_integration_budget_errors.rs",
            "crates/workspace_tests/tests/vb_5xs4_test_loop_inventory_red.rs",
        ]
    );
    assert_eq!(follow_up_beads, vec!["vb-te1i", "vb-rpch", "vb-0sps"]);
    let related_beads: Vec<(&str, &str)> = scenarios
        .iter()
        .filter(|scenario| scenario.id.starts_with("VB-BDD-CATALOG-"))
        .map(|scenario| (scenario.id, scenario.related_bead))
        .collect();
    assert_eq!(
        related_beads,
        vec![
            ("VB-BDD-CATALOG-002", "vb-qi37.8"),
            ("VB-BDD-CATALOG-003", "vb-core-yaml-e2e-chain"),
            ("VB-BDD-CATALOG-004", "vb-vt2f"),
            ("VB-BDD-CATALOG-005", "vb-te1i"),
            ("VB-BDD-CATALOG-006", "vb-rpch"),
            ("VB-BDD-CATALOG-007", "vb-0sps"),
            ("VB-BDD-CATALOG-008", "vb-ssei"),
            ("VB-BDD-CATALOG-009", "vb-e4mt"),
            ("VB-BDD-CATALOG-010", "vb-5xs4"),
        ]
    );
}

#[test]
fn test_catalog_direct_runtime_api_row_points_to_executable_evidence_when_vt2f_is_done() {
    let scenarios = catalog();

    let direct_api_row: Vec<&Scenario> = scenarios
        .iter()
        .filter(|scenario| scenario.id == "VB-BDD-CATALOG-004")
        .collect();

    assert_eq!(direct_api_row.len(), 1);
    let row = direct_api_row.first().copied();
    assert_eq!(
        row.map(|scenario| scenario.executable_evidence_target),
        Some(Some(
            "crates/workspace_tests/tests/vb_vt2f_direct_runtime_api_acceptance.rs"
        ))
    );
    assert_eq!(
        row.map(|scenario| scenario.deferred_follow_up_bead),
        Some(None)
    );
    assert_eq!(row.map(|scenario| scenario.related_bead), Some("vb-vt2f"));
}

#[test]
fn test_catalog_gate_fails_when_behavior_has_no_scenario() {
    let scenarios = [];

    let validation = validate_catalog(&scenarios);

    assert_eq!(validation, Err(CatalogValidationError::EmptyCatalog));
}

#[test]
fn test_catalog_gate_fails_when_scenario_has_no_test_target() {
    let scenarios = [Scenario {
        id: "VB-BDD-CATALOG-BAD-TARGET",
        master_behavior: "bad target fixture",
        given: "a catalog row",
        when: "the target is blank",
        then: "the row is rejected",
        public_surface: "workspace test boundary",
        fixture: "isolated bad catalog fixture",
        expected_outcome: Some("rejected"),
        expected_error: None,
        durability_profile: "none",
        related_bead: "vb-hxm0",
        executable_evidence_target: None,
        deferred_follow_up_bead: None,
    }];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::MissingEvidenceDisposition {
            scenario_id: "VB-BDD-CATALOG-BAD-TARGET".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_executable_target_is_missing() {
    let mut scenario = valid_bad_scenario("VB-BDD-CATALOG-MISSING-FILE");
    scenario.executable_evidence_target = Some("crates/workspace_tests/tests/missing.rs");
    assert_eq!(
        validate_catalog(&[scenario]),
        Err(CatalogValidationError::InvalidExecutableEvidenceTarget {
            scenario_id: "VB-BDD-CATALOG-MISSING-FILE".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_follow_up_is_disguised_as_executable_evidence() {
    let scenarios = [Scenario {
        id: "VB-BDD-CATALOG-BAD-EVIDENCE",
        master_behavior: "bad evidence fixture",
        given: "a catalog row with a follow-up bead",
        when: "the follow-up is labeled executable evidence",
        then: "the row is rejected",
        public_surface: "workspace test boundary",
        fixture: "isolated bad catalog fixture",
        expected_outcome: Some("rejected"),
        expected_error: None,
        durability_profile: "none",
        related_bead: "vb-hxm0",
        executable_evidence_target: Some("follow-up bead vb-hxm0"),
        deferred_follow_up_bead: None,
    }];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::InvalidExecutableEvidenceTarget {
            scenario_id: "VB-BDD-CATALOG-BAD-EVIDENCE".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_deferred_gap_does_not_match_related_bead() {
    let scenarios = [Scenario {
        id: "VB-BDD-CATALOG-BAD-FOLLOW-UP",
        master_behavior: "bad follow-up fixture",
        given: "a catalog row with a mismatched bead",
        when: "the row is deferred",
        then: "the mismatch is rejected",
        public_surface: "workspace test boundary",
        fixture: "isolated bad catalog fixture",
        expected_outcome: Some("rejected"),
        expected_error: None,
        durability_profile: "none",
        related_bead: "vb-hxm0",
        executable_evidence_target: None,
        deferred_follow_up_bead: Some("vb-other"),
    }];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::InvalidDeferredFollowUpBead {
            scenario_id: "VB-BDD-CATALOG-BAD-FOLLOW-UP".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_given_when_then_is_missing() {
    let mut scenario = valid_bad_scenario("VB-BDD-CATALOG-MISSING-GWT");
    scenario.given = "";
    let scenarios = [scenario];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::MissingGivenWhenThen {
            scenario_id: "VB-BDD-CATALOG-MISSING-GWT".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_exact_assertion_is_missing() {
    let mut scenario = valid_bad_scenario("VB-BDD-CATALOG-MISSING-ASSERTION");
    scenario.expected_outcome = None;
    scenario.expected_error = None;
    let scenarios = [scenario];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::MissingExactAssertion {
            scenario_id: "VB-BDD-CATALOG-MISSING-ASSERTION".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_evidence_dispositions_conflict() {
    let mut scenario = valid_bad_scenario("VB-BDD-CATALOG-CONFLICTING-EVIDENCE");
    scenario.deferred_follow_up_bead = Some("vb-hxm0");
    let scenarios = [scenario];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::ConflictingEvidenceDisposition {
            scenario_id: "VB-BDD-CATALOG-CONFLICTING-EVIDENCE".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_public_surface_names_private_or_helper_api() {
    let mut scenario = valid_bad_scenario("VB-BDD-CATALOG-PRIVATE-SURFACE");
    scenario.public_surface = "private helper module";
    let scenarios = [scenario];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::PrivateSurface {
            scenario_id: "VB-BDD-CATALOG-PRIVATE-SURFACE".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_fixture_is_not_isolated() {
    let mut scenario = valid_bad_scenario("VB-BDD-CATALOG-SHARED-FIXTURE");
    scenario.fixture = "shared catalog fixture";
    let scenarios = [scenario];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::SharedFixture {
            scenario_id: "VB-BDD-CATALOG-SHARED-FIXTURE".to_owned(),
        })
    );
}

#[test]
fn test_catalog_gate_fails_when_scenario_id_is_duplicate() {
    let first = valid_bad_scenario("VB-BDD-CATALOG-DUPLICATE");
    let second = valid_bad_scenario("VB-BDD-CATALOG-DUPLICATE");
    let scenarios = [first, second];

    let validation = validate_catalog(&scenarios);

    assert_eq!(
        validation,
        Err(CatalogValidationError::DuplicateScenarioId {
            scenario_id: "VB-BDD-CATALOG-DUPLICATE".to_owned(),
        })
    );
}
