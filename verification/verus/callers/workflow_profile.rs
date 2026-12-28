const CALLS: [&str; 2] = ["profile_policy::needs_analysis", "profile_policy::detect"];

#[path = "crates/vb_core/src/workflow/ir_profile.rs"]
mod ir_profile {
pub(super) fn validate_profile(
    parts: &WorkflowParts,
    profile: WorkflowIrProfile,
) -> Result<(), WorkflowError> {
    if super::profile_policy::needs_analysis(profile) {
        return Ok(());
    }

    let offender = parts.nodes.iter().find(|node| is_concurrent(&node.kind));
    if let Some(node) = offender {
        return Err(WorkflowError::ConcurrentProfileRequired { step: node.id });
    }

    Ok(())
}
pub(super) fn is_concurrent(kind: &CompiledNodeKind) -> bool {
    super::profile_policy::needs_analysis(super::profile_policy::detect(
        super::concurrent_ownership::is_start(kind),
        matches!(kind, CompiledNodeKind::ConcurrentLaneEnd { .. }),
        matches!(kind, CompiledNodeKind::ConcurrentGroupJoin { .. }),
    ))
}
}

#[path = "crates/vb_core/src/workflow/profile_construct.rs"]
mod profile_construct {
impl CompiledWorkflow {
    fn checked_concurrent_requirements(
        parts: &WorkflowParts,
        profile: WorkflowIrProfile,
    ) -> Result<Option<ConcurrentRequirements>, WorkflowError> {
        if !super::super::profile_policy::needs_analysis(profile) {
            return Ok(None);
        }
        let super::super::concurrent_analyze::ConcurrentValidation {
            regions,
            requirements,
        } = super::super::concurrent_analyze::validate_after_common(parts)?;
        drop(regions);
        Ok(Some(ConcurrentRequirements::new(
            requirements.frames,
            requirements.groups,
        )))
    }
}
}
