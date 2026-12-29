use super::*;
use velvet_ballistics_workspace_tests::try_assert_eq;

#[test]
fn test_catalog_lists_every_master_doc_behavior_by_scenario_id() -> io::Result<()> {
    let scenarios = catalog();

    super::vb_kyyf_cross_run_determinism::verify_public_evidence();
    write_vb_kyyf_traceability(scenarios)?;
    let evidence = fs::metadata(workspace_root()?.join(VB_KYYF_TRACEABILITY_PATH))?;
    assert_master_catalog(scenarios, evidence.len());
    let mut stale = *scenarios
        .iter()
        .find(|s| s.id == "BDD-KYYF-001")
        .ok_or_else(|| io::Error::other("missing determinism scenario"))?;
    stale.executable_evidence_target = Some(".evidence/vb-kyyf/storage-replay-resume.md");
    try_assert_eq!(
        validate_catalog(&[stale]),
        Err(CatalogValidationError::InvalidExecutableEvidenceTarget {
            scenario_id: stale.id.to_owned(),
        })
    )
    .map_err(io::Error::other)?;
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
    let fixture = include_str!("../fixtures/acceptance-traceability.json").trim();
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

    super::vb_kyyf_cross_run_determinism::publish_report(&target, &report)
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
    try_assert_eq!(missing, Vec::<(&str, &str)>::new()).map_err(io::Error::other)?;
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

#[path = "vb_hxm0_acceptance_catalog_cases_part2.rs"]
mod vb_hxm0_acceptance_catalog_cases_part2;
