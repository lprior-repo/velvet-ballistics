use super::*;

#[test]
fn choose_width_counts_branch_body_steps() -> Result<(), Box<dyn std::error::Error>> {
    let branches = vec![
        crate::ChooseBranch {
            when: "0".to_string(),
            steps: vec![choose_body_set_step("body_a", "1")],
        },
        crate::ChooseBranch {
            when: "1".to_string(),
            steps: vec![
                choose_body_set_step("body_b", "2"),
                choose_body_set_step("body_c", "3"),
            ],
        },
    ];
    let width = choose_width(&branches)?;
    check_assert_eq!(width, 4, "ChooseSlot plus three body nodes");
    Ok(())
}

#[test]
fn choose_width_64_empty_branches_returns_1() -> Result<(), Box<dyn std::error::Error>> {
    let branches: Vec<crate::ChooseBranch> = (0..64)
        .map(|i| crate::ChooseBranch {
            when: i.to_string(),
            steps: vec![],
        })
        .collect();
    let width = choose_width(&branches)?;
    check_assert_eq!(width, 1, "ChooseSlot only, no body nodes");
    Ok(())
}

#[test]
fn lower_canonical_choose_accepts_two_branches() {
    let branches = vec![
        crate::ChooseBranch {
            when: "0".to_string(),
            steps: vec![],
        },
        crate::ChooseBranch {
            when: "1".to_string(),
            steps: vec![],
        },
    ];
    let step_names: [Box<str>; 2] = [Box::from("pick"), Box::from("done")];
    let mut builder = crate::SlotCompiler::new();
    let result = lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("done"),
        Some(vb_core::ids::StepIdx::new(1)),
        &step_names,
        &mut builder,
    );
    assert!(
        result.is_ok(),
        "two-branch choose must compile: {:?}",
        result
    );
}

#[test]
fn lower_canonical_choose_single_body_set_targets_body_start()
-> Result<(), Box<dyn std::error::Error>> {
    let branches = vec![crate::ChooseBranch {
        when: "0".to_string(),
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
    )?;

    check_assert_eq!(builder.nodes.len(), 2, "ChooseSlot plus body node");
    check_assert_eq!(
        builder.nodes.first().ok_or("missing builder.nodes[0]")?.id,
        vb_core::ids::StepIdx::new(0)
    );
    match &builder
        .nodes
        .first()
        .ok_or("missing builder.nodes[0]")?
        .kind
    {
        vb_core::CompiledNodeKind::ChooseSlot { branches, .. } => {
            check_assert_eq!(
                branches.first().ok_or("missing branches[0]")?.target,
                vb_core::ids::StepIdx::new(1)
            );
        }
        other => return Err(format!("expected ChooseSlot, got {other:?}").into()),
    }
    Ok(())
}

#[test]
fn lower_canonical_choose_multi_body_steps_chain_to_common_next()
-> Result<(), Box<dyn std::error::Error>> {
    let branches = vec![crate::ChooseBranch {
        when: "0".to_string(),
        steps: vec![
            choose_body_set_step("body_a", "7"),
            choose_body_set_step("body_b", "8"),
        ],
    }];
    let step_names: [Box<str>; 2] = [Box::from("pick"), Box::from("done")];
    let mut builder = crate::SlotCompiler::new();
    lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("done"),
        Some(vb_core::ids::StepIdx::new(3)),
        &step_names,
        &mut builder,
    )?;

    check_assert_eq!(builder.nodes.len(), 3, "ChooseSlot plus two body nodes");
    match &builder
        .nodes
        .first()
        .ok_or("missing builder.nodes[0]")?
        .kind
    {
        vb_core::CompiledNodeKind::ChooseSlot { branches, .. } => {
            check_assert_eq!(
                branches.first().ok_or("missing branches[0]")?.target,
                vb_core::ids::StepIdx::new(1)
            );
        }
        other => return Err(format!("expected ChooseSlot, got {other:?}").into()),
    }
    check_assert_eq!(
        builder
            .nodes
            .get(1)
            .ok_or("missing builder.nodes[1]")?
            .routing
            .next,
        vb_core::workflow::NodeContinuation::Step(vb_core::ids::StepIdx::new(2))
    );
    check_assert_eq!(
        builder
            .nodes
            .get(2)
            .ok_or("missing builder.nodes[2]")?
            .routing
            .next,
        vb_core::workflow::NodeContinuation::Step(vb_core::ids::StepIdx::new(3))
    );
    Ok(())
}

#[test]
fn lower_canonical_choose_rejects_unknown_otherwise_label() -> Result<(), Box<dyn std::error::Error>>
{
    let branches = vec![crate::ChooseBranch {
        when: "0".to_string(),
        steps: vec![],
    }];
    let step_names: [Box<str>; 1] = [Box::from("pick")];
    let mut builder = crate::SlotCompiler::new();
    let result = lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("missing"),
        Some(vb_core::ids::StepIdx::new(1)),
        &step_names,
        &mut builder,
    );
    match result {
        Err(crate::CompileErrors(errors)) => {
            check_condition!(
                errors.iter().any(|e| matches!(e, crate::CompileError::UnknownStepLabel { label, .. } if label.as_ref() == "missing")),
                "unknown otherwise label must return UnknownStepLabel with actual label text, got: {:?}",
                errors
            );
        }
        other => {
            return Err(format!(
                "expected error for unknown otherwise label, got: {:?}",
                other
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn lower_canonical_choose_rejects_65_branches() -> Result<(), Box<dyn std::error::Error>> {
    let branches: Vec<crate::ChooseBranch> = (0..65)
        .map(|i| crate::ChooseBranch {
            when: i.to_string(),
            steps: vec![],
        })
        .collect();
    let step_names: [Box<str>; 2] = [Box::from("pick"), Box::from("done")];
    let mut builder = crate::SlotCompiler::new();
    let result = lower_canonical_choose(
        0,
        vb_core::ids::StepIdx::new(0),
        &branches,
        Some("done"),
        Some(vb_core::ids::StepIdx::new(1)),
        &step_names,
        &mut builder,
    );
    match result {
        Err(crate::CompileErrors(errors)) => {
            check_condition!(
                errors.iter().any(|e| matches!(e, crate::CompileError::PrimitiveLoweringLimitExceeded { primitive, field, value, limit } if *primitive == "choose" && *field == "branches" && *value == 65 && *limit == 64)),
                "65-branch choose must fail with PrimitiveLoweringLimitExceeded, got: {:?}",
                errors
            );
        }
        other => return Err(format!("expected error for 65 branches, got: {:?}", other).into()),
    }
    Ok(())
}
