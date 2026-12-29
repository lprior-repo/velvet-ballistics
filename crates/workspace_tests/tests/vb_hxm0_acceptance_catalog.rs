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
        "table-loop labels require behavior and case identity",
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

mod vb_hxm0_acceptance_catalog_cases;

#[test]
fn loop_inventory_claim_is_limited_to_label_identity() {
    let row = catalog()
        .iter()
        .find(|scenario| scenario.id == "VB-BDD-CATALOG-010");
    assert_eq!(
        row.map(|scenario| scenario.master_behavior),
        Some("table-loop labels require behavior and case identity")
    );
}

mod vb_kyyf_cross_run_determinism;
