//! Validate the outstanding question before accepting its response.
use super::AnswerRefusal as R;
use vb_core::{RuntimePolicy, SlotIdx, StepIdx};
use vb_storage::{AcceptedArtifact, EventSeq, JournalEvent as E, RunPolicyPin};

pub(super) fn answer_slot(
    events: &[E],
    latest: Option<&E>,
    artifact: &AcceptedArtifact,
    boundary_seq: EventSeq,
) -> Result<SlotIdx, R> {
    let step = question(latest, boundary_seq)?;
    let [E::RunAccepted { workflow, .. }, admission, rest @ ..] = events else {
        return Err(R::MissingAdmission);
    };
    let (digest, pin, policy) = binding(admission)?;
    if *workflow != artifact.source_digest
        || digest != artifact.digest
        || pin != RunPolicyPin::Pinned(artifact.policy_digest)
    {
        return Err(R::ForeignWorkflow);
    }
    if rest.iter().any(invalid_history) {
        return Err(R::InvalidHistory);
    }
    let plan = vb_storage::admission::verify_accepted_artifact_for_policy(artifact, policy)
        .map_err(|_| R::InvalidArtifact)?;
    let (_, slot, _) = plan.ask_resume(step).ok_or(R::InvalidStep)?;
    Ok(slot)
}

fn question(latest: Option<&E>, boundary_seq: EventSeq) -> Result<StepIdx, R> {
    let (step, seq) = match latest {
        Some(E::AskScheduledEvent {
            step, seq, attempt, ..
        }) if *attempt != 0 => (*step, *seq),
        Some(E::AskAnsweredEvent { .. }) => return Err(R::Resolved),
        _ => return Err(R::NotAsk),
    };
    if seq != boundary_seq {
        return Err(R::StaleBoundary);
    }
    Ok(step)
}

fn binding(admission: &E) -> Result<(vb_core::WorkflowDigest, RunPolicyPin, RuntimePolicy), R> {
    match admission {
        E::RunAdmission {
            artifact_digest,
            policy_pin,
            policy,
            ..
        }
        | E::RunAdmissionBudget {
            artifact_digest,
            policy_pin,
            policy,
            ..
        } => Ok((*artifact_digest, *policy_pin, *policy)),
        _ => Err(R::MissingAdmission),
    }
}

fn invalid_history(event: &E) -> bool {
    matches!(
        event,
        E::RunAccepted { .. }
            | E::RunAdmission { .. }
            | E::RunAdmissionBudget { .. }
            | E::RunFinished { .. }
            | E::RunAnswered { .. }
            | E::RunKilled { .. }
    )
}
