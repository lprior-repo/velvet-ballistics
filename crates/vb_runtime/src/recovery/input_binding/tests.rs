use super::*;
use crate::recovery::readers::RowReader;
use vb_core::{
    CompiledInputConstraint, CompiledInputSlot, CompiledNodeKind, InputSlotKind, StepIdx,
    WorkflowParts,
};
use vb_storage::{RunInputBinding, RunPolicyPin};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn workflow() -> TestResult<CompiledWorkflow> {
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "input_scope".into(),
        digest: WorkflowDigest::from_bytes([1; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([0, 1].map(|i| CompiledInputSlot {
            slot: SlotIdx::new(i),
            kind: InputSlotKind::I64,
            constraint: CompiledInputConstraint::required(),
        })),
        nodes: Box::new([vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        )]),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: Box::new([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: vb_core::ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })?)
}

fn admission() -> TestResult<JournalEvent> {
    let plan = workflow()?;
    Ok(JournalEvent::RunAdmissionBudget {
        run: RunId::new(7),
        seq: vb_storage::EventSeq::new(1),
        artifact_digest: plan.digest(),
        input_digest: RunInputBinding::Digest(plan.digest()),
        policy_pin: RunPolicyPin::Pinned(plan.digest()),
        granted_capabilities: vb_core::CapabilitySet::empty(),
        policy: vb_core::RuntimePolicy::Strict,
        budget: vb_core::AggregateResourceBudget::from_workflow(&plan)?,
    })
}

#[test]
fn requires_budget_digest_and_pin() -> TestResult {
    let bound = admission()?;
    check_condition!(admission_is_new_bound(&bound));
    for (digest, pin) in [(false, true), (true, false), (false, false)] {
        let mut row = bound.clone();
        if let JournalEvent::RunAdmissionBudget {
            input_digest,
            policy_pin,
            ..
        } = &mut row
        {
            if !digest {
                *input_digest = RunInputBinding::LegacyUnbound;
            }
            if !pin {
                *policy_pin = RunPolicyPin::Unverified;
            }
        }
        check_condition!(!admission_is_new_bound(&row));
    }
    check_condition!(!admission_is_new_bound(&JournalEvent::RunAccepted {
        run: RunId::new(7),
        seq: vb_storage::EventSeq::ZERO,
        workflow: workflow()?.digest()
    }));
    Ok(())
}

#[test]
fn current_requires_unique_matching_run() -> TestResult {
    let mut rows = AdmissionRows::default();
    let row = admission()?;
    let run = row.run_id();
    let missing = "current_admission_missing_or_invalid";
    check_condition!(
        matches!(current_admission_for_run(&rows, run), Err(RuntimeError::RecoveryCannotResume {reason}) if reason == missing)
    );
    rows.push(&row);
    check_assert_eq!(current_admission_for_run(&rows, run)?, &row);
    check_condition!(
        matches!(current_admission_for_run(&rows,RunId::new(8)),Err(RuntimeError::RecoveryCannotResume {reason}) if reason == "admission_run_mismatch")
    );
    rows.push(&row);
    check_condition!(
        matches!(current_admission_for_run(&rows, run), Err(RuntimeError::RecoveryCannotResume {reason}) if reason == missing)
    );
    Ok(())
}

#[test]
fn roots_use_slot_not_position_and_reject_missing_declarations() -> TestResult {
    let plan = workflow()?;
    let first = (SlotIdx::new(1), SlotValue::I64(42));
    let last = (SlotIdx::ZERO, SlotValue::I64(11));
    let record = RunInputsRecord::new(
        RunId::new(7),
        plan.digest(),
        plan.digest(),
        &plan,
        Box::new([first, last]),
    )?;
    let secret = Some(Taint::Secret);
    check_assert_eq!(
        roots_with_taints(&record, &[Some(Taint::Clean), secret])?,
        vec![
            (first.0, first.1, Taint::Secret),
            (last.0, last.1, Taint::Clean)
        ]
    );
    for declarations in [&[secret][..], &[None, secret][..]] {
        check_condition!(
            matches!(roots_with_taints(&record,declarations),Err(RuntimeError::Recovery {error}) if error == "retained input declaration missing")
        );
    }
    Ok(())
}
