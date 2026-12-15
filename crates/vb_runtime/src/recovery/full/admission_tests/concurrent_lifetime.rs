#![forbid(unsafe_code)]

use super::*;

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
fn concurrent_recovery_respects_a_shorter_recorded_lifetime_and_rejects_larger_caps()
-> proptest::test_runner::TestCaseResult {
    let workflow = concurrent_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let profile_cap = vb_core::BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds;
    let required = AggregateResourceBudget::from_workflow(&workflow)?;

    let mut shorter = required;
    shorter.max_run_time_seconds = 3;
    validate_recorded_budget_limits(&shorter, &required)?;
    validate_recorded_budget_limits(&required, &required)?;

    let mut larger = required;
    larger.max_run_time_seconds = profile_cap.checked_add(1).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("profile lifetime cap overflow")
    })?;
    proptest::prop_assert_eq!(
        validate_recorded_budget_limits(&larger, &required),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );
    let mut zero = required;
    zero.max_run_time_seconds = 0;
    proptest::prop_assert_eq!(
        validate_recorded_budget_limits(&zero, &required),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );

    let artifact =
        vb_storage::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let run = RunId::new(210);
    let shorter_admission = admission_with(&artifact, run, shorter)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let wire_before = postcard::to_allocvec(&shorter_admission)?;
    validate_recovered_admission_evidence(evidence_for(
        &workflow,
        run,
        &shorter_admission,
        &artifact,
    ))?;
    proptest::prop_assert_eq!(
        shorter_admission
            .budget()
            .map_or(0, |budget| budget.max_run_time_seconds),
        3,
        "recovery must preserve the recorded shorter lifetime as the effective cap"
    );
    proptest::prop_assert_eq!(
        postcard::to_allocvec(&shorter_admission)?,
        wire_before,
        "recovery must not rewrite the admission"
    );

    let larger_admission = admission_with(&artifact, run, larger)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    proptest::prop_assert_eq!(
        validate_recovered_admission_evidence(evidence_for(
            &workflow,
            run,
            &larger_admission,
            &artifact,
        )),
        Err(cannot_resume_error("admission_budget_lifetime_invalid"))
    );

    proptest::prop_assert_eq!(
        required.max_run_time_seconds,
        profile_cap,
        "concurrent recovery must bind the default profile lifetime cap"
    );
    proptest::prop_assert_ne!(
        required.max_run_time_seconds,
        required.max_trace_events,
        "the concurrent lifetime must never degrade to the traversed step count"
    );
    Ok(())
}
