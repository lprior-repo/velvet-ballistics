use super::*;

#[test]
fn lower_canonical_choose_emits_no_yaml_strings() {
    let branches = vec![crate::ChooseBranch {
        when: "5".to_string(),
        steps: vec![choose_body_set_step("body_a", "42")],
    }];
    let step_names: [Box<str>; 2] = [Box::from("pick"), Box::from("done")];
    let mut builder = crate::SlotCompiler::new();
    lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("done"),
        Some(vb_core::ids::StepIdx::new(2)),
        &step_names,
        &mut builder,
    )
    .expect("choose must lower");
    match &builder.nodes[0].kind {
        vb_core::CompiledNodeKind::ChooseSlot {
            branches: slot_branches,
            ..
        } => {
            assert!(!slot_branches.is_empty(), "must have at least one branch");
            assert_eq!(
                slot_branches[0].condition,
                vb_core::ids::SlotIdx::new(5),
                "condition must be SlotIdx(5), parsed from when string '5'"
            );
        }
        other => panic!("expected ChooseSlot, got {other:?}"),
    }
}

#[test]
fn slot_compiler_records_unique_indices() {
    let branches = vec![crate::ChooseBranch {
        when: "1".to_string(),
        steps: vec![choose_body_set_step("body_a", "7")],
    }];
    let step_names: [Box<str>; 2] = [Box::from("pick"), Box::from("done")];
    let mut builder = crate::SlotCompiler::new();
    lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("done"),
        Some(vb_core::ids::StepIdx::new(2)),
        &step_names,
        &mut builder,
    )
    .expect("choose must lower");
    assert!(
        builder.nodes[1].output.slot().is_some(),
        "body Set node must have an output slot assigned"
    );
    match &builder.nodes[0].kind {
        vb_core::CompiledNodeKind::ChooseSlot {
            branches: slot_branches,
            ..
        } => {
            assert_eq!(
                slot_branches[0].condition,
                vb_core::ids::SlotIdx::new(1),
                "condition must be SlotIdx(1) from when string '1'"
            );
        }
        other => panic!("expected ChooseSlot, got {other:?}"),
    }
}

#[test]
fn lower_canonical_choose_slots_disjoint_from_conditions() {
    let branches = vec![crate::ChooseBranch {
        when: "99".to_string(),
        steps: vec![choose_body_set_step("body_a", "42")],
    }];
    let step_names: [Box<str>; 2] = [Box::from("pick"), Box::from("done")];
    let mut builder = crate::SlotCompiler::new();
    lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("done"),
        Some(vb_core::ids::StepIdx::new(2)),
        &step_names,
        &mut builder,
    )
    .expect("choose must lower");
    let condition_slot = vb_core::ids::SlotIdx::new(99);
    let body_output_slot = builder.nodes[1]
        .output
        .slot()
        .expect("body Set node must have an output slot");
    assert_ne!(
        condition_slot, body_output_slot,
        "condition slot ({condition_slot:?}) must be disjoint from body output slot ({body_output_slot:?})"
    );
    match &builder.nodes[0].kind {
        vb_core::CompiledNodeKind::ChooseSlot {
            branches: slot_branches,
            ..
        } => {
            assert_eq!(
                slot_branches[0].condition, condition_slot,
                "condition must be SlotIdx(99)"
            );
        }
        other => panic!("expected ChooseSlot, got {other:?}"),
    }
    assert_eq!(builder.nodes[1].id, vb_core::ids::StepIdx::new(1));
    assert!(
        matches!(
            &builder.nodes[1].kind,
            vb_core::CompiledNodeKind::SetConst { .. }
        ),
        "body node must be SetConst"
    );
}

#[test]
fn lower_canonical_choose_otherwise_target_past_body() {
    let branches = vec![crate::ChooseBranch {
        when: "0".to_string(),
        steps: vec![
            choose_body_set_step("body_a", "7"),
            choose_body_set_step("body_b", "8"),
        ],
    }];
    let step_names: [Box<str>; 4] = [
        Box::from("pick"),
        Box::from("body_a"),
        Box::from("body_b"),
        Box::from("done"),
    ];
    let mut builder = crate::SlotCompiler::new();
    lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("done"),
        Some(vb_core::ids::StepIdx::new(3)),
        &step_names,
        &mut builder,
    )
    .expect("choose with otherwise must lower");
    match &builder.nodes[0].kind {
        vb_core::CompiledNodeKind::ChooseSlot { otherwise, .. } => {
            let target = otherwise
                .step()
                .expect("otherwise must be set when label is provided");
            assert_eq!(
                target,
                vb_core::ids::StepIdx::new(3),
                "otherwise must target node at StepIdx(3) past body span, got {target:?}"
            );
            assert_ne!(
                target,
                vb_core::ids::StepIdx::new(1),
                "otherwise must not target first body node"
            );
            assert_ne!(
                target,
                vb_core::ids::StepIdx::new(2),
                "otherwise must not target last body node"
            );
        }
        other => panic!("expected ChooseSlot, got {other:?}"),
    }
}
