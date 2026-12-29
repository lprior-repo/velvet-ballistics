use super::*;

const ROUTES: &str = r#"for id in ["west", "east"] {
    assert!(valid(id), "behavior=routes request; case={id}");
}
for id in dynamic {
    assert!(valid(id), "behavior=routes request; case={id}");
}
for id in ["north", "south"] {
    assert!(valid(id), "behavior=routes request; case={other}");
}
for id in ["north", "south"] {
    assert!(valid(id), "behavior=routes request; case=fixed");
}"#;

#[test]
fn only_bound_case_labels_supply_loop_local_evidence() {
    let result = scan_test_file(
        candidate_file("tests/routes.rs"),
        SourceText::Text(ROUTES.to_owned()),
    );
    let pattern = |line, evidence| {
        LoopPattern::new(
            "tests/routes.rs",
            location(line, 1),
            LoopPatternKind::TableLoop,
            1,
            evidence,
        )
    };
    assert_eq!(
        result,
        Ok(vec![
            pattern(
                1,
                LabelEvidence::BehaviorAndCases {
                    behavior: behavior("routes request"),
                    cases: cases(&["west", "east"])
                }
            ),
            pattern(4, LabelEvidence::Absent),
            pattern(7, LabelEvidence::Absent),
            pattern(10, LabelEvidence::Absent),
        ])
    );
}

fn blank_case_error() -> InventoryError {
    InventoryError::PolicyViolation {
        rule: "safe_label_cases_nonempty".to_owned(),
        field: "cases".to_owned(),
    }
}

#[test]
fn blank_case_cannot_be_classified_as_safe() {
    let evidence = LabelEvidence::BehaviorAndCases {
        behavior: behavior("routing"),
        cases: cases(&["west", " "]),
    };
    let pattern = LoopPattern::new(
        "tests/routes.rs",
        location(1, 1),
        LoopPatternKind::TableLoop,
        1,
        evidence,
    );
    assert_eq!(
        classify_loop_pattern(pattern, LabelingPolicy::RequireBehaviorAndCaseIdentity),
        Err(blank_case_error())
    );
}

#[test]
fn blank_case_cannot_be_assigned_as_safe() {
    let risk = LoopRisk::Risky {
        finding_id: fid("routes"),
        reason: RiskReason::MissingCaseIdentity,
        required_action: DispositionKind::RepairRequired,
    };
    let assignment = AssignmentEvidence::SafeLabelEvidence {
        behavior: behavior("routing"),
        cases: cases(&["west", " "]),
    };
    assert_eq!(
        assign_disposition(risk, assignment),
        Err(blank_case_error())
    );
}

#[test]
fn blank_case_cannot_be_counted_as_safe() {
    let disposition = Disposition::SafeLabelingProven {
        behavior_evidence: behavior("routing"),
        case_evidence: cases(&["west", " "]),
    };
    let finding = Finding::risky("routes", RiskReason::MissingCaseIdentity, Some(disposition));
    assert_eq!(
        validate_inventory(Inventory::from_findings(vec![finding])),
        Err(blank_case_error())
    );
}
