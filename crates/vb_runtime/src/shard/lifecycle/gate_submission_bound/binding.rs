use crate::shard::helpers::gate_binding::{Compared, Part, first_difference};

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

    fn verify_bound_gate_authority(
        record: &BoundGateOutcomeRecord,
        gate: &BoundManualGate,
        opening_seq: u64,
    ) -> RuntimeResult<()> {
        let mismatch = || RuntimeError::GateEvaluationFailed {
            source: crate::manual_gate::GateError::BoundReceiptMismatch,
        };
        if !matches!(
            record.record.outcome,
            vb_core::manual_gate::GateOutcome::Approved
                | vb_core::manual_gate::GateOutcome::BreakGlassApproved
        ) {
            return Ok(());
        }
        let receipt = record
            .bound_receipt
            .as_ref()
            .filter(|receipt| receipt.opening_seq.get() == opening_seq)
            .ok_or_else(mismatch)?;
        match crate::manual_gate::verify_bound_receipt(receipt, gate) {
            Ok(true) => Ok(()),
            Ok(false) => Err(mismatch()),
            Err(source) => Err(RuntimeError::GateEvaluationFailed { source }),
        }
    }
}
