#![forbid(unsafe_code)]
//! vb-vbdhm regression: concurrent lifetime recovery. A concurrent workflow
//! binds the explicit `BoundednessPolicy::DEFAULT` lifetime cap, and strict
//! recovery of a previously recorded admission must respect a shorter
//! recorded concurrent lifetime while rejecting a larger one.

use super::*;

/// The checked `ConcurrentV3` shape proven by the shipping concurrent
/// constructor suite: one `TogetherConcurrentStart` lane with a pure
/// `SetConst` body, lane end, group join, and finish. The lane body is pure
/// so the action-contract bijection (gate 12) holds with no contracts.
fn concurrent_workflow() -> TestResult<CompiledWorkflow> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("recovered-concurrent-lifetime-budget"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([
            vb_core::node(
                StepIdx::new(0),
                CompiledNodeKind::TogetherConcurrentStart {
                    branches: Box::new([StepIdx::new(1)]),
                    join: StepIdx::new(3),
                },
                None,
                None,
            ),
            vb_core::node(
                StepIdx::new(1),
                CompiledNodeKind::SetConst {
                    value: vb_core::ids::ConstIdx::new(0),
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(2)),
            ),
            vb_core::node(
                StepIdx::new(2),
                CompiledNodeKind::ConcurrentLaneEnd {
                    owner: StepIdx::new(0),
                    result: None,
                },
                None,
                Some(StepIdx::new(3)),
            ),
            vb_core::node(
                StepIdx::new(3),
                CompiledNodeKind::ConcurrentGroupJoin {
                    owner: StepIdx::new(0),
                },
                Some(SlotIdx::new(2)),
                Some(StepIdx::new(4)),
            ),
            vb_core::node(
                StepIdx::new(4),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::ConstValue::I64(42)]),
        slot_count: 3,
        symbols_count: 1,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::from([]),
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::I64,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let canonical = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&canonical).as_bytes());
    Ok(CompiledWorkflow::try_from_concurrent_parts(parts)?)
}

fn evidence_for<'a>(
    workflow: &'a CompiledWorkflow,
    run: RunId,
    admission: &'a RunAdmission,
    artifact: &'a vb_storage::admission::AcceptedArtifact,
) -> RecoveredAdmissionEvidence<'a> {
    RecoveredAdmissionEvidence {
        context: RecoveredAdmissionContext {
            run,
            expected_workflow: workflow.digest(),
            runtime_policy: RuntimePolicy::Strict,
        },
        admission,
        artifact,
        workflow,
    }
}

fn admission_with(
    artifact: &vb_storage::admission::AcceptedArtifact,
    run: RunId,
    budget: AggregateResourceBudget,
) -> TestResult<RunAdmission> {
    Ok(RunAdmission::with_budget(
        artifact.digest,
        run,
        CapabilitySet::empty(),
        RuntimePolicy::Strict,
        budget,
    )
    .with_policy_pin(vb_storage::RunPolicyPin::Pinned(artifact.policy_digest))
    .with_input_digest(vb_storage::RunInputBinding::Digest(input_digest()?)))
}

#[test]
fn concurrent_recovery_respects_a_shorter_recorded_lifetime_and_rejects_larger_caps() -> TestResult
{
    let workflow = concurrent_workflow()?;
    let profile_cap = vb_core::BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds;
    let required = AggregateResourceBudget::from_workflow(&workflow)?;

    // The recovery semantics below are independent of the lifetime fix: they
    // compare the recorded cap against the required cap. The profile-cap pin
    // on the required budget runs last, so the full concurrent recovery
    // pipeline is exercised before the fix-dependent assertion.

    // A previously recorded shorter concurrent lifetime is respected: the
    // recorded cap stays the effective bound, and the exact profile cap is
    // respected at the boundary.
    let mut shorter = AggregateResourceBudget::from_workflow(&workflow)?;
    shorter.max_run_time_seconds = 3;
    validate_recorded_budget_limits(&shorter, &required)?;
    validate_recorded_budget_limits(&required, &required)?;

    // A larger cap is rejected, and so is a zero lifetime.
    let mut larger = AggregateResourceBudget::from_workflow(&workflow)?;
    larger.max_run_time_seconds = profile_cap
        .checked_add(1)
        .ok_or("profile lifetime cap overflow")?;
    assert_eq!(
        validate_recorded_budget_limits(&larger, &required),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );
    let mut zero = AggregateResourceBudget::from_workflow(&workflow)?;
    zero.max_run_time_seconds = 0;
    assert_eq!(
        validate_recorded_budget_limits(&zero, &required),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );

    // The full recovery evidence path honors the shorter recorded lifetime
    // without rewriting it, and still rejects a larger recorded cap.
    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let run = RunId::new(210);
    let shorter_admission = admission_with(&artifact, run, shorter)?;
    let wire_before = postcard::to_allocvec(&shorter_admission)?;
    validate_recovered_admission_evidence(evidence_for(
        &workflow,
        run,
        &shorter_admission,
        &artifact,
    ))?;
    assert_eq!(
        shorter_admission.budget().map_or(0, |budget| budget.max_run_time_seconds),
        3,
        "recovery must preserve the recorded shorter lifetime as the effective cap"
    );
    assert_eq!(
        postcard::to_allocvec(&shorter_admission)?,
        wire_before,
        "recovery must not rewrite the admission"
    );

    let larger_admission = admission_with(&artifact, run, larger)?;
    assert_eq!(
        validate_recovered_admission_evidence(evidence_for(
            &workflow,
            run,
            &larger_admission,
            &artifact,
        )),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );

    // The required concurrent budget binds the explicit profile cap, never
    // the traversed step count.
    assert_eq!(
        required.max_run_time_seconds, profile_cap,
        "concurrent recovery must bind the default profile lifetime cap"
    );
    assert_ne!(
        required.max_run_time_seconds, required.max_trace_events,
        "the concurrent lifetime must never degrade to the traversed step count"
    );
    Ok(())
}