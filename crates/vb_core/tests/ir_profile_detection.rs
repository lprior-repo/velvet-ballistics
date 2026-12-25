use vb_core::ids::{ConstIdx, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::ConstValue;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowError, WorkflowIrProfile,
    WorkflowParts, node, profile_for_parts, try_from_parts_detected,
};

fn parts_with(
    nodes: Box<[vb_core::workflow::CompiledNode]>,
    names: Box<[Box<str>]>,
) -> WorkflowParts {
    WorkflowParts {
        name: "profile-detection".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes,
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([ConstValue::I64(7)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: names,
        input_slots: Box::new([]),
    }
}

fn legacy_parts() -> WorkflowParts {
    let set = node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    parts_with(
        Box::new([set, finish]),
        Box::new(["set".into(), "finish".into()]),
    )
}

fn together_parts() -> WorkflowParts {
    let start = node(
        StepIdx::new(0),
        CompiledNodeKind::TogetherConcurrentStart {
            branches: Box::new([StepIdx::new(1)]),
            join: StepIdx::new(3),
        },
        None,
        None,
    );
    let lane = node(
        StepIdx::new(1),
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(2)),
    );
    let lane_end = node(
        StepIdx::new(2),
        CompiledNodeKind::ConcurrentLaneEnd {
            owner: StepIdx::new(0),
            result: None,
        },
        None,
        Some(StepIdx::new(3)),
    );
    let join = node(
        StepIdx::new(3),
        CompiledNodeKind::ConcurrentGroupJoin {
            owner: StepIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(4)),
    );
    let finish = node(
        StepIdx::new(4),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    parts_with(
        Box::new([start, lane, lane_end, join, finish]),
        Box::new([
            "start".into(),
            "lane".into(),
            "lane_end".into(),
            "join".into(),
            "finish".into(),
        ]),
    )
}

#[test]
fn concurrent_parts_are_refused_by_the_legacy_constructor_only()
-> Result<(), Box<dyn std::error::Error>> {
    let parts = together_parts();
    if profile_for_parts(&parts) != WorkflowIrProfile::ConcurrentV3 {
        return Err("concurrent node kinds must classify as ConcurrentV3".into());
    }
    if CompiledWorkflow::try_from_parts(parts.clone())
        != Err(WorkflowError::ConcurrentProfileRequired {
            step: StepIdx::ZERO,
        })
    {
        return Err("legacy constructor must keep refusing concurrent kinds".into());
    }
    let detected = try_from_parts_detected(parts)?;
    if detected.ir_profile() != WorkflowIrProfile::ConcurrentV3 {
        return Err("detected constructor must keep the concurrent profile".into());
    }
    Ok(())
}

#[test]
fn legacy_parts_stay_on_the_legacy_profile() -> Result<(), Box<dyn std::error::Error>> {
    let parts = legacy_parts();
    if profile_for_parts(&parts) != WorkflowIrProfile::LegacyV2 {
        return Err("plain node kinds must classify as LegacyV2".into());
    }
    let detected = try_from_parts_detected(parts)?;
    if detected.ir_profile() != WorkflowIrProfile::LegacyV2 {
        return Err("detected constructor must keep the legacy profile".into());
    }
    Ok(())
}
