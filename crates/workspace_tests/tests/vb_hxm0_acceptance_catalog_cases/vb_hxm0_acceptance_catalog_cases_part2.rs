use super::*;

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
fn test_catalog_gate_fails_when_evidence_target_is_missing() {
    let mut scenario = valid_bad_scenario("VB-BDD-CATALOG-MISSING-EVIDENCE");
    scenario.executable_evidence_target = Some(".evidence/vb-x/missing.md");
    assert_eq!(
        validate_catalog(&[scenario]),
        Err(CatalogValidationError::InvalidExecutableEvidenceTarget {
            scenario_id: "VB-BDD-CATALOG-MISSING-EVIDENCE".to_owned(),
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
