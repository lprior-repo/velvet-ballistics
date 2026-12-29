use super::*;

#[cfg(test)]
#[path = "validation/authority_tests.rs"]
mod authority_tests;
#[path = "validation/derived_admission.rs"]
mod derived_admission;
#[path = "validation/durable_admission.rs"]
mod durable_admission;
#[path = "validation/reschedule_kernel.rs"]
mod reschedule_kernel;
#[path = "validation/retry_tail.rs"]
mod retry_tail;
#[path = "validation/tail_kernel.rs"]
mod tail_kernel;
#[cfg(test)]
#[path = "validation/timer_guard_tests.rs"]
mod timer_guard_tests;
use super::timer_rows::FailureRow;
pub(super) use retry_tail::{ScheduledRetryAction, scheduled_action};
use retry_tail::{
    scheduled_retry_action, validate_rescheduled_action, validate_rescheduled_ticket,
    validate_retry_tail,
};

/// The checkpoint of a retry timer, if it agrees with the admission, the plan and the rows
/// in front of it.
pub(super) fn prove_timer(
    row: &JournalEvent,
    timer: &RetryTimerV1,
    failure: Option<FailureRow>,
    schedules: &[ScheduledRetryAction],
    facts: &CheckpointFacts<'_>,
) -> RuntimeResult<RunCheckpointV1> {
    timer.validate()?;
    let checkpoint: RunCheckpointV1 =
        postcard::from_bytes(&timer.checkpoint).map_err(|_| invalid("checkpoint decode"))?;
    let recovered = facts.run.recovered;
    let contracts = &recovered.artifact.action_contracts;
    checkpoint
        .validate_against(
            &recovered.workflow,
            facts.run.admission.artifact_digest(),
            contracts,
        )
        .map_err(|error| invalid(&error.to_string()))?;
    validate_checkpoint_binding(row, timer, &checkpoint, facts)?;
    validate_failed_prefix(timer, failure, schedules, &recovered.workflow, contracts)?;
    Ok(checkpoint)
}

fn validate_checkpoint_binding(
    row: &JournalEvent,
    timer: &RetryTimerV1,
    checkpoint: &RunCheckpointV1,
    facts: &CheckpointFacts<'_>,
) -> RuntimeResult<()> {
    let (run, place) = timer_place(row)?;
    if run != facts.run.run {
        return Err(invalid("event run mismatch"));
    }
    let admission = checkpoint
        .admission
        .as_ref()
        .ok_or_else(|| invalid("admission missing"))?;
    validate_checkpoint_admission(admission, facts)?;
    validate_checkpoint_schedule(checkpoint, run, place, timer, &facts.run.recovered.workflow)
}

fn timer_place(
    row: &JournalEvent,
) -> RuntimeResult<(RunId, (vb_storage::EventSeq, vb_core::StepIdx, u16))> {
    match row {
        JournalEvent::RetryTimerScheduled {
            run,
            seq,
            step,
            attempt,
            ..
        } => Ok((*run, (*seq, *step, *attempt))),
        _ => Err(invalid("event shape")),
    }
}

pub(super) fn validate_checkpoint_admission(
    admission: &crate::admission::RunAdmission,
    facts: &CheckpointFacts<'_>,
) -> RuntimeResult<()> {
    let recovered = facts.run.recovered;
    crate::recovery::validate_recovered_admission_evidence(
        crate::recovery::RecoveredAdmissionEvidence {
            context: crate::recovery::RecoveredAdmissionContext {
                run: facts.run.run,
                expected_workflow: facts.run.workflow_digest,
                runtime_policy: facts.run.admission.policy(),
            },
            admission,
            artifact: &recovered.artifact,
            workflow: &recovered.workflow,
        },
    )?;
    validate_derived_admission(admission, &recovered.artifact)?;
    validate_admission_matches_rows(admission, facts)
}

fn validate_derived_admission(
    admission: &crate::admission::RunAdmission,
    artifact: &vb_storage::AcceptedArtifact,
) -> RuntimeResult<()> {
    use vb_core::RuntimePolicy;
    let stage = derived_admission::evidence(
        admission.policy() == RuntimePolicy::Strict,
        admission.policy() == RuntimePolicy::Journaled,
        admission.idempotency_attested() == artifact.verification.idempotency_attested.as_ref(),
    );
    let same_decision = matches!(stage, derived_admission::Evidence::CheckCompatibility)
        && admission.ir_compat_decision()
            == Some(
                crate::admission::check_artifact_ir_version(artifact)
                    .map_err(|_| invalid("artifact compatibility decision"))?,
            );
    if !derived_admission::accepts(stage, same_decision) {
        return Err(invalid(
            "checkpoint derived admission authority differs from artifact",
        ));
    }
    Ok(())
}

fn validate_admission_matches_rows(
    admission: &crate::admission::RunAdmission,
    facts: &CheckpointFacts<'_>,
) -> RuntimeResult<()> {
    let recorded = facts.run.admission;
    if !durable_admission::agrees(durable_admission::Agreement {
        artifact: admission.artifact_digest() == recorded.artifact_digest(),
        policy: admission.policy() == recorded.policy(),
        pin: admission.policy_pin() == recorded.policy_pin(),
        budget: admission.budget() == recorded.budget(),
        grants: admission.granted_capabilities() == recorded.granted_capabilities(),
        tenant: admission.tenant() == facts.tenant,
    }) {
        return Err(invalid(
            "checkpoint admission differs from durable admission",
        ));
    }
    Ok(())
}

fn validate_checkpoint_schedule(
    checkpoint: &RunCheckpointV1,
    run: RunId,
    schedule: (vb_storage::EventSeq, vb_core::StepIdx, u16),
    timer: &RetryTimerV1,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<()> {
    let (seq, step, attempt) = schedule;
    let ticket = timer.failed_ticket;
    let node = workflow.node(step).ok_or_else(|| invalid("step missing"))?;
    let policy = node.retry.ok_or_else(|| invalid("policy missing"))?;
    validate_checkpoint_ticket_fields(checkpoint, run, (seq, step, attempt), ticket, timer)?;
    if ticket.capacity != policy.max_attempts
        || timer.next_attempt > policy.max_attempts
        || timer.deadline_unix_ms.checked_sub(timer.scheduled_unix_ms) != Some(policy.delay_ms)
        || timer.generation != seq.get()
        || !matches!(node.kind, vb_core::CompiledNodeKind::Do { action, .. } if action == ticket.action)
    {
        return Err(invalid("checkpoint/failure/policy identity mismatch"));
    }
    Ok(())
}

fn validate_checkpoint_ticket_fields(
    checkpoint: &RunCheckpointV1,
    run: RunId,
    schedule: (vb_storage::EventSeq, vb_core::StepIdx, u16),
    ticket: vb_core::ActionTicket,
    timer: &RetryTimerV1,
) -> RuntimeResult<()> {
    let (seq, step, attempt) = schedule;
    if checkpoint.run_id != run
        || ticket.run != run
        || ticket.step != step
        || ticket.run_attempt != attempt
        || checkpoint.run_attempt.get() != attempt
        || checkpoint.retry_step != step
        || checkpoint.prior_seq.checked_add(1) != Some(seq.get())
        || checkpoint.action_attempts.get(step.as_usize()).copied() != Some(timer.next_attempt)
    {
        return Err(invalid("checkpoint/failure/policy identity mismatch"));
    }
    Ok(())
}

fn validate_failed_prefix(
    timer: &RetryTimerV1,
    failure: Option<FailureRow>,
    schedules: &[ScheduledRetryAction],
    workflow: &CompiledWorkflow,
    contracts: &[vb_core::action::ActionContract],
) -> RuntimeResult<()> {
    let ticket = timer.failed_ticket;
    validate_failure_adjacency(failure, ticket)?;
    let schedule = failed_ticket_schedule(schedules, ticket)?;
    let contract = contracts
        .get(usize::from(ticket.action.get()))
        .filter(|contract| contract.id == ticket.action)
        .ok_or_else(|| invalid("action contract"))?;
    validate_failed_schedule_identity(ticket, workflow, schedule, contract)
}

fn validate_failure_adjacency(
    failure: Option<FailureRow>,
    ticket: vb_core::ActionTicket,
) -> RuntimeResult<()> {
    let failed = FailureRow {
        run: ticket.run,
        step: ticket.step,
        action: ticket.action,
        attempt: ticket.attempt,
    };
    if failure != Some(failed) {
        return Err(invalid("timer is not adjacent to the exact action failure"));
    }
    Ok(())
}

/// Only the last schedule of each step can be the one that failed.
pub(super) fn replace_schedule(
    schedules: &mut Vec<ScheduledRetryAction>,
    next: ScheduledRetryAction,
) {
    let step = next.ticket.step.get();
    schedules.retain(|old| !reschedule_kernel::schedules(Some(old.ticket.step.get()), step));
    schedules.push(next);
}

fn failed_ticket_schedule(
    schedules: &[ScheduledRetryAction],
    ticket: vb_core::ActionTicket,
) -> RuntimeResult<&ScheduledRetryAction> {
    schedules
        .iter()
        .rev()
        .find(|event| {
            reschedule_kernel::schedules(Some(event.ticket.step.get()), ticket.step.get())
        })
        .ok_or_else(|| invalid("missing failed ticket schedule"))
}

fn validate_failed_schedule_identity(
    ticket: vb_core::ActionTicket,
    workflow: &CompiledWorkflow,
    schedule: &ScheduledRetryAction,
    contract: &vb_core::action::ActionContract,
) -> RuntimeResult<()> {
    let node = workflow
        .node(ticket.step)
        .ok_or_else(|| invalid("action node"))?;
    let digest = crate::recovery::action_contract_abi_digest(contract)?;
    if schedule.ticket != ticket
        || node.output.slot() != Some(schedule.output)
        || schedule.action_abi_digest != digest
        || !matches!(node.kind, vb_core::CompiledNodeKind::Do { input: expected, .. } if expected == schedule.input)
    {
        return Err(invalid("failed ticket schedule identity mismatch"));
    }
    Ok(())
}

pub(super) fn retry_action_boundary(
    tail: &[JournalEvent],
    timer: &RetryTimerV1,
    workflow: &CompiledWorkflow,
    contracts: &[vb_core::action::ActionContract],
) -> RuntimeResult<Option<(RecoveredRunBoundary, u64)>> {
    let ticket = timer.failed_ticket;
    let Some(action) = scheduled_retry_action(tail, ticket)? else {
        return Ok(None);
    };
    let charge = validate_retry_tail(tail, ticket, action.ticket, timer.generation)?;
    validate_rescheduled_ticket(ticket, action.ticket, timer)?;
    validate_rescheduled_action(&action, workflow, contracts)?;
    Ok(Some((
        RecoveredRunBoundary::from_pending_action(
            crate::recovery::RecoveredPendingActionTicket::new(
                action.seq,
                action.ticket,
                action.input,
                action.output,
                action.action_abi_digest,
            ),
        ),
        charge,
    )))
}
