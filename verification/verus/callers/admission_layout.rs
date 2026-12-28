const CALLS: [&str; 7] = ["admission_layout::layout", "admission_layout::fields", "read_admission", "deserialize_admission", "deserialize_bound_admission", "deserialize_pinned_admission", "deserialize_pinned_admission_bound"];
#[path = "crates/vb_storage/src/events/identity.rs"]
mod identity {
impl JournalEvent {
    #[must_use]
    pub const fn record_kind(&self) -> RecordKind {
        match self {
            Self::RunContinuation { carrier: _ } => RecordKind::RunContinuation,
            Self::RetryTimerScheduled { .. } => RecordKind::RetryTimerScheduled,
            Self::RunAccepted { .. } => RecordKind::RunAccepted,
            Self::RunAdmission {
                input_digest,
                policy_pin,
                ..
            } => {
                use crate::admission_layout::Layout;
                match crate::admission_layout::layout(
                    matches!(input_digest, crate::RunInputBinding::Digest(_)),
                    matches!(policy_pin, crate::RunPolicyPin::Pinned(_)),
                ) {
                    Layout::Legacy => RecordKind::RunAdmission,
                    Layout::Bound => RecordKind::RunAdmissionBound,
                    Layout::Pinned => RecordKind::RunAdmissionPinned,
                    Layout::Both => RecordKind::RunAdmissionBoundPinned,
                }
            }
            Self::RetryCheckpoint { .. } => RecordKind::RetryCheckpoint,
            Self::StepStarted { .. } => RecordKind::StepStarted,
            Self::StepSucceeded { .. } => RecordKind::StepSucceeded,
            Self::StepFailed { .. } => RecordKind::StepFailed,
            Self::ActionScheduled { .. } => RecordKind::ActionScheduled,
            Self::ActionCompletedEvent { .. } => RecordKind::ActionCompleted,
            Self::ActionScheduledTicket { .. } => RecordKind::ActionScheduledTicket,
            Self::ActionCompletedEnvelope { .. } => RecordKind::ActionCompletedEnvelope,
            Self::ActionFailedEvent { .. } => RecordKind::ActionFailed,
            Self::ActionAbandoned { .. } => RecordKind::ActionAbandoned,
            Self::SlotWrittenEvent { .. } => RecordKind::SlotWritten,
            Self::WaitScheduledEvent { .. } => RecordKind::WaitScheduled,
            Self::AskScheduledEvent { .. } => RecordKind::AskScheduled,
            Self::AskAnsweredEvent { .. } => RecordKind::AskAnswered,
            Self::WaitResolvedEvent { .. } => RecordKind::WaitResolved,
            Self::RetryScheduledEvent { .. } => RecordKind::RetryScheduled,
            Self::RunCancelled { .. } => RecordKind::RunCancelled,
            Self::RunKilled { .. } => RecordKind::RunKilled,
            Self::RunFinished { .. } => RecordKind::RunFinished,
            Self::RunFailedEvent { .. } => RecordKind::RunFailed,
            Self::RunResumed { .. } => RecordKind::RunResumed,
            Self::RunRetried { .. } => RecordKind::RunRetried,
            Self::RunAnswered { .. } => RecordKind::RunAnswered,
            Self::AskTimedOutEvent { .. } => RecordKind::AskTimedOut,
            Self::PolicyDecisionEvent { .. } => RecordKind::PolicyDecision,
            Self::GateDecisionEvent { .. } => RecordKind::GateDecision,
            Self::GateOpenedEvent { .. } => RecordKind::GateOpened,
            Self::CompatibilityDecisionEvent { .. } => RecordKind::CompatibilityDecision,
            Self::RunAdmissionBudget { .. } => RecordKind::RunAdmissionBudget,
            Self::TenantAdmissionEvent { .. } => RecordKind::TenantAdmission,
            Self::GateOpenedBoundEvent { .. } => RecordKind::GateOpenedBound,
            Self::GateDecisionBoundEvent { .. } => RecordKind::GateDecisionBound,
            Self::RunBudgetOriginEvent { .. } => RecordKind::RunBudgetOrigin,
            Self::SuspensionDeadlineEvent { .. } => RecordKind::SuspensionDeadline,
        }
    }
}
}
#[path = "crates/vb_storage/src/events/wire_deserialize_run.rs"]
mod wire_deserialize_run {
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
}
#[path = "crates/vb_storage/src/events/wire_serialize_admission.rs"]
mod wire_serialize_admission {
fn serialize_admission_payload<S>(
    serializer: S,
    fields: AdmissionFields<'_>,
    binding: &crate::RunInputBinding,
    pin: &crate::RunPolicyPin,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    use crate::admission_layout::Layout;
    let shape = crate::admission_layout::layout(
        matches!(binding, crate::RunInputBinding::Digest(_)),
        matches!(pin, crate::RunPolicyPin::Pinned(_)),
    );
    match (shape, binding, pin) {
        (Layout::Legacy, _, _) => {
            serialize_record_kind_variant(serializer, TAG_RUN_ADMISSION, "RunAdmission", &fields)
        }
        (Layout::Bound, crate::RunInputBinding::Digest(digest), _) => {
            serialize_bound_admission_payload(serializer, fields, digest)
        }
        (Layout::Pinned | Layout::Both, _, crate::RunPolicyPin::Pinned(policy_digest)) => {
            serialize_pinned_admission_payload(serializer, fields, binding, policy_digest)
        }
        _ => serialize_routing_error::<S>(),
    }
}
}
