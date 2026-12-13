use super::Runtime;
use super::registered_executor::RegisteredExecutionError;
use crate::{RuntimeError, RuntimeResult};
use vb_core::ActionTicket;
use vb_core::Taint;
use vb_core::policy::{DecisionCode, DecisionRecord, PinnedAdmissionPolicy, PolicyLayer};
use vb_storage::journal::EmergencyDenyState;

pub(super) struct AdmissionEvalContext {
    pub ticket: ActionTicket,
    pub admission_pin: PinnedAdmissionPolicy,
    pub encoded_bytes: Vec<u8>,
    pub input_taint: Taint,
}

impl Runtime {
    fn dispatch_policy_decision(&self, decision: DecisionRecord) -> RuntimeResult<DecisionRecord> {
        if decision.layer == PolicyLayer::Emergency {
            return Ok(decision);
        }

        if decision.admission == PinnedAdmissionPolicy::Unverified {
            return Ok(DecisionRecord {
                ticket: decision.ticket,
                admission: decision.admission,
                current_live: decision.current_live,
                input_digest: decision.input_digest,
                taint: decision.taint,
                outcome: DecisionCode::Denied,
                layer: PolicyLayer::Admission,
                emergency_influence: decision.emergency_influence,
                compat_influence: decision.compat_influence,
            });
        }

        Ok(decision)
    }

    pub(super) fn evaluate_admission_and_persist(
        &mut self,
        ctx: AdmissionEvalContext,
    ) -> Result<DecisionRecord, RegisteredExecutionError> {
        let durable_emergency = self.read_durable_emergency_state()?;
        if durable_emergency {
            self.live_policy.activate_emergency_deny();
        }
        let decision = self.live_policy.evaluate(
            ctx.ticket,
            ctx.admission_pin,
            &ctx.encoded_bytes,
            ctx.input_taint,
        )?;
        let decision = self.dispatch_policy_decision(decision)?;
        let shard = self.shard_for_mut(ctx.ticket.run)?;
        shard.append_policy_decision_strict(decision.clone())?;
        if decision.outcome != DecisionCode::Allowed {
            return Err(RegisteredExecutionError::PolicyDenied(Box::new(decision)));
        }
        Ok(decision)
    }

    pub(super) fn configure_live_policy_helper(
        &mut self,
        digest: vb_core::policy::PolicyDigest,
        rule: vb_core::policy::PolicyRule,
    ) {
        self.live_policy.configure(digest, rule);
    }

    pub(super) fn activate_emergency_deny_helper(&mut self) -> RuntimeResult<()> {
        let journal = self
            .journal
            .storage_journal()
            .ok_or(RuntimeError::RecoveryNotAvailable)?;
        let state = journal.activate_emergency_deny()?;
        if !matches!(state, EmergencyDenyState::Active) {
            return Err(RuntimeError::RecoveryNotAvailable);
        }
        self.live_policy.activate_emergency_deny();
        Ok(())
    }

    fn read_durable_emergency_state(&self) -> RuntimeResult<bool> {
        let journal = self
            .journal
            .storage_journal()
            .ok_or(RuntimeError::RecoveryNotAvailable)?;
        let state = journal.emergency_deny_state()?;
        Ok(matches!(state, EmergencyDenyState::Active))
    }
}
