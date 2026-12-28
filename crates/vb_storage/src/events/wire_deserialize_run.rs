#![forbid(unsafe_code)]

use super::super::super::JournalEvent;
use crate::RecordKind;
use serde::de::{self, VariantAccess};

pub(super) fn deserialize<'de, A>(kind: RecordKind, variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    use crate::admission_layout::Layout;
    match kind {
        RecordKind::RunAdmission => read_admission(Layout::Legacy, variant),
        RecordKind::RunAdmissionBound => read_admission(Layout::Bound, variant),
        RecordKind::RunAdmissionPinned => read_admission(Layout::Pinned, variant),
        RecordKind::RunAdmissionBoundPinned => read_admission(Layout::Both, variant),
        RecordKind::RunAccepted => deserialize_accepted(variant),
        RecordKind::RunAdmissionBudget => deserialize_budget_admission(variant),
        RecordKind::TenantAdmission => deserialize_tenant_admission(variant),
        RecordKind::RunBudgetOrigin => deserialize_budget_origin(variant),
        RecordKind::RetryCheckpoint => deserialize_retry_checkpoint(variant),
        RecordKind::RunCancelled => deserialize_cancelled(variant),
        RecordKind::RunKilled => deserialize_killed(variant),
        RecordKind::RunFinished => deserialize_finished(variant),
        RecordKind::RunFailed => deserialize_failed(variant),
        RecordKind::RunResumed => deserialize_resumed(variant),
        RecordKind::RunRetried => deserialize_retried(variant),
        RecordKind::RunAnswered => deserialize_answered(variant),
        _ => Err(de::Error::custom("record kind is not a run event")),
    }
}

fn read_admission<'de, A: VariantAccess<'de>>(
    layout: crate::admission_layout::Layout,
    variant: A,
) -> Result<JournalEvent, A::Error> {
    match crate::admission_layout::fields(layout) {
        (false, false) => deserialize_admission(variant),
        (true, false) => deserialize_bound_admission(variant),
        (false, true) => deserialize_pinned_admission(variant),
        (true, true) => deserialize_pinned_admission_bound(variant),
    }
}

fn deserialize_retry_checkpoint<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, attempt, step, payload_digest, payload) = variant.newtype_variant()?;
    Ok(JournalEvent::RetryCheckpoint {
        run,
        seq,
        attempt,
        step,
        payload_digest,
        payload,
    })
}

fn deserialize_accepted<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, workflow) = variant.newtype_variant()?;
    Ok(JournalEvent::RunAccepted { run, seq, workflow })
}

fn deserialize_admission<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, artifact_digest, granted_capabilities, policy) = variant.newtype_variant()?;
    Ok(JournalEvent::RunAdmission {
        run,
        seq,
        artifact_digest,
        input_digest: crate::RunInputBinding::LegacyUnbound,
        policy_pin: crate::RunPolicyPin::Unverified,
        granted_capabilities,
        policy,
    })
}

fn deserialize_budget_admission<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, artifact_digest, input_digest, policy_pin, granted_capabilities, policy, budget) =
        variant.newtype_variant()?;
    Ok(JournalEvent::RunAdmissionBudget {
        run,
        seq,
        artifact_digest,
        input_digest,
        policy_pin,
        granted_capabilities,
        policy,
        budget,
    })
}

fn deserialize_tenant_admission<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, tenant, cost_units) = variant.newtype_variant()?;
    Ok(JournalEvent::TenantAdmissionEvent {
        run,
        seq,
        tenant,
        cost_units,
    })
}

fn deserialize_budget_origin<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, started_millis) = variant.newtype_variant()?;
    Ok(JournalEvent::RunBudgetOriginEvent {
        run,
        seq,
        started_millis,
    })
}

fn deserialize_bound_admission<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, artifact_digest, input_digest, granted_capabilities, policy) =
        variant.newtype_variant()?;
    Ok(JournalEvent::RunAdmission {
        run,
        seq,
        artifact_digest,
        input_digest: crate::RunInputBinding::Digest(input_digest),
        policy_pin: crate::RunPolicyPin::Unverified,
        granted_capabilities,
        policy,
    })
}

fn deserialize_pinned_admission<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, artifact_digest, policy_digest, granted_capabilities, policy) =
        variant.newtype_variant()?;
    Ok(JournalEvent::RunAdmission {
        run,
        seq,
        artifact_digest,
        input_digest: crate::RunInputBinding::LegacyUnbound,
        policy_pin: crate::RunPolicyPin::Pinned(policy_digest),
        granted_capabilities,
        policy,
    })
}

fn deserialize_pinned_admission_bound<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, artifact_digest, input_digest, policy_digest, granted_capabilities, policy) =
        variant.newtype_variant()?;
    Ok(JournalEvent::RunAdmission {
        run,
        seq,
        artifact_digest,
        input_digest: crate::RunInputBinding::Digest(input_digest),
        policy_pin: crate::RunPolicyPin::Pinned(policy_digest),
        granted_capabilities,
        policy,
    })
}

fn deserialize_cancelled<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, attempt, reason) = variant.newtype_variant()?;
    Ok(JournalEvent::RunCancelled {
        run,
        seq,
        attempt,
        reason,
    })
}

fn deserialize_killed<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, attempt) = variant.newtype_variant()?;
    Ok(JournalEvent::RunKilled { run, seq, attempt })
}

fn deserialize_finished<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, result, attempt) = variant.newtype_variant()?;
    Ok(JournalEvent::RunFinished {
        run,
        seq,
        result,
        attempt,
    })
}

fn deserialize_failed<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, attempt) = variant.newtype_variant()?;
    Ok(JournalEvent::RunFailedEvent { run, seq, attempt })
}

fn deserialize_resumed<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, timestamp) = variant.newtype_variant()?;
    Ok(JournalEvent::RunResumed {
        run,
        seq,
        timestamp,
    })
}

fn deserialize_retried<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, timestamp) = variant.newtype_variant()?;
    Ok(JournalEvent::RunRetried {
        run,
        seq,
        timestamp,
    })
}

fn deserialize_answered<'de, A>(variant: A) -> Result<JournalEvent, A::Error>
where
    A: VariantAccess<'de>,
{
    let (run, seq, slot_idx, answer, timestamp) = variant.newtype_variant()?;
    Ok(JournalEvent::RunAnswered {
        run,
        seq,
        slot_idx,
        answer,
        timestamp,
    })
}
