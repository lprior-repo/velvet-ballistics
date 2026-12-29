const CALLS: [&str; 1] = ["gate_binding::first_difference"];

#[path = "crates/vb_runtime/src/shard/lifecycle/gate_submission_bound/binding.rs"]
mod binding {
impl Shard {
    fn check_bound_binding(
        state: &crate::shard::types::RunState,
        gate: &BoundManualGate,
    ) -> RuntimeResult<()> {
        let difference = first_difference(Self::bound_binding_facts(state, gate)?);
        let field = match difference {
            None => return Ok(()),
            Some(Part::Artifact) => "artifact_digest",
            Some(Part::Attempt) => "attempt",
            Some(Part::Policy) => "policy_digest",
            Some(Part::Input) => "input_digest",
        };
        Err(binding_error(gate, field))
    }

    fn bound_binding_facts(
        state: &crate::shard::types::RunState,
        gate: &BoundManualGate,
    ) -> RuntimeResult<Compared> {
        let binding = gate.binding;
        let admission = state
            .admission
            .as_ref()
            .ok_or_else(|| binding_error(gate, "admission"))?;
        Ok(Compared {
            same_artifact: admission.artifact_digest().as_bytes()
                == binding.artifact_digest.as_bytes(),
            bound_attempt: binding.attempt,
            run_attempt: state.run_attempt.get(),
            same_policy: matches!(
                admission.policy_pin(),
                vb_storage::RunPolicyPin::Pinned(digest)
                    if digest.as_bytes() == binding.policy_digest.as_bytes()
            ),
            same_input: admission.input_digest()
                == vb_storage::RunInputBinding::Digest(vb_core::ids::WorkflowDigest::from_bytes(
                    binding.input_digest.as_bytes(),
                )),
        })
    }
}
}

#[path = "crates/vb_runtime/src/runtime/registered_executor/gate_approval.rs"]
mod gate_approval {

fn verified_policy_digest(
    pin: vb_core::policy::PinnedAdmissionPolicy,
) -> Result<GateDigest, RegisteredExecutionError> {
    match pin {
        vb_core::policy::PinnedAdmissionPolicy::Artifact(digest) => {
            Ok(GateDigest::from_bytes(digest.as_bytes()))
        }
        vb_core::policy::PinnedAdmissionPolicy::Unverified => {
            Err(ExecutorError::Unauthorized.into())
        }
    }
}

fn verify_live_binding(
    events: &[JournalEvent],
    approval: &BoundApprovalReceipt,
    context: &RegisteredActionContext,
    ticket: ActionTicket,
) -> Result<(), RegisteredExecutionError> {
    let (input, policy) = admission_binding(events, ticket.run)?;
    let expected_policy = verified_policy_digest(context.admission_pin)?;
    let expected = GateBinding {
        artifact_digest: GateDigest::from_bytes(context.artifact.digest.as_bytes()),
        policy_digest: expected_policy,
        input_digest: input,
        attempt: ticket.run_attempt,
    };
    let difference = first_difference(Compared {
        same_artifact: approval.binding.artifact_digest == expected.artifact_digest,
        bound_attempt: approval.binding.attempt,
        run_attempt: ticket.run_attempt,
        same_policy: approval.binding.policy_digest == expected_policy && policy == expected_policy,
        same_input: approval.binding.input_digest == input,
    });
    if !expected.is_valid() || difference.is_some() {
        return Err(ExecutorError::Unauthorized.into());
    }
    Ok(())
}

fn verify_bound_dispatch(
    events: &[JournalEvent],
    approval: &BoundApprovalReceipt,
    receipt_digest: GateDigest,
    scoped: &ScopedGrant,
    context: &RegisteredActionContext,
    ticket: ActionTicket,
) -> Result<(), RegisteredExecutionError> {
    verify_receipt_fields(approval, receipt_digest, scoped, ticket)?;
    verify_live_binding(events, approval, context, ticket)?;
    super::gate_authority::verify_durable_pair(events, approval, ticket)?;
    Ok(())
}
}
