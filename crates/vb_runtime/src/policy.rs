#![forbid(unsafe_code)]

use crate::RuntimeResult;
use vb_core::action::ActionTicket;
use vb_core::policy::{
    CurrentLivePolicy, DecisionCode, DecisionRecord, InfluenceState, PinnedAdmissionPolicy,
    PolicyDigest, PolicyLayer, PolicyRule,
};
use vb_core::value::Taint;

mod digest;
use digest::compute_input_digest;

pub struct LivePolicy {
    current_live: CurrentLivePolicy,
    emergency_deny_active: bool,
}

impl Default for LivePolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl LivePolicy {
    #[must_use]
    pub fn new() -> Self {
        Self {
            current_live: CurrentLivePolicy::Unconfigured,
            emergency_deny_active: false,
        }
    }

    #[must_use]
    pub fn live(&self) -> &CurrentLivePolicy {
        &self.current_live
    }

    #[must_use]
    pub fn emergency_active(&self) -> bool {
        self.emergency_deny_active
    }

    pub fn configure(&mut self, digest: PolicyDigest, rule: PolicyRule) {
        self.current_live = CurrentLivePolicy::Configured { digest, rule };
    }

    pub fn activate_emergency_deny(&mut self) {
        self.emergency_deny_active = true;
    }

    pub fn evaluate(
        &self,
        ticket: ActionTicket,
        pinned_admission: PinnedAdmissionPolicy,
        input_bytes: &[u8],
        taint: Taint,
    ) -> RuntimeResult<DecisionRecord> {
        let input_digest = compute_input_digest(input_bytes, taint, ticket)?;
        let live_identity = self.current_live.identity();

        let (outcome, layer, emergency_influence) = self.evaluate_layer(ticket, taint)?;

        Ok(DecisionRecord {
            ticket,
            admission: pinned_admission,
            current_live: live_identity,
            input_digest,
            taint,
            outcome,
            layer,
            emergency_influence,
            compat_influence: InfluenceState::NotEvaluated,
        })
    }

    fn evaluate_layer(
        &self,
        ticket: ActionTicket,
        taint: Taint,
    ) -> RuntimeResult<(DecisionCode, PolicyLayer, InfluenceState)> {
        if self.emergency_deny_active {
            return Ok((
                DecisionCode::Denied,
                PolicyLayer::Emergency,
                InfluenceState::Active,
            ));
        }

        self.evaluate_live_layer(ticket, taint)
    }

    fn evaluate_live_layer(
        &self,
        ticket: ActionTicket,
        taint: Taint,
    ) -> RuntimeResult<(DecisionCode, PolicyLayer, InfluenceState)> {
        if matches!(taint, Taint::Secret | Taint::DerivedFromSecret) {
            return Ok(live_denied());
        }
        match &self.current_live {
            CurrentLivePolicy::Configured { rule, .. } if rule.action == ticket.action => {
                Ok((rule.code, PolicyLayer::Live, InfluenceState::Inactive))
            }
            CurrentLivePolicy::Unconfigured | CurrentLivePolicy::Configured { .. } => {
                Ok(live_denied())
            }
        }
    }
}

fn live_denied() -> (DecisionCode, PolicyLayer, InfluenceState) {
    (
        DecisionCode::Denied,
        PolicyLayer::Live,
        InfluenceState::Inactive,
    )
}

#[cfg(test)]
#[path = "policy/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "policy/ticket_field_variation_tests.rs"]
mod ticket_field_variation_tests;

#[cfg(test)]
#[path = "policy/taint_tests.rs"]
mod taint_tests;

#[cfg(test)]
#[path = "policy/emergency_and_admission_tests.rs"]
mod emergency_and_admission_tests;

#[cfg(test)]
mod taint_enforcement_tests {
    use super::*;
    use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};

    fn sample_ticket(action: u16) -> ActionTicket {
        ActionTicket {
            run: RunId::new(11),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(action),
            run_attempt: 1,
            attempt: 1,
            idempotency_key: 0,
            capacity: 4,
            fencing_token: 0,
        }
    }

    fn allowed_policy(action: u16) -> LivePolicy {
        let mut policy = LivePolicy::new();
        policy.configure(
            PolicyDigest::from_bytes([0x5A; 32]),
            PolicyRule {
                action: ActionId::new(action),
                code: DecisionCode::Allowed,
            },
        );
        policy
    }

    #[test]
    fn secret_and_derived_secret_taints_are_denied_even_with_allowed_rule()
    -> proptest::test_runner::TestCaseResult {
        let policy = allowed_policy(7);
        for taint in [Taint::Secret, Taint::DerivedFromSecret] {
            let record = policy.evaluate(
                sample_ticket(7),
                PinnedAdmissionPolicy::Unverified,
                b"secret-payload",
                taint,
            )?;
            proptest::prop_assert_eq!(record.outcome, DecisionCode::Denied);
            proptest::prop_assert_eq!(record.layer, PolicyLayer::Live);
            proptest::prop_assert_eq!(record.emergency_influence, InfluenceState::Inactive);
            proptest::prop_assert_eq!(record.taint, taint);
        }
        Ok(())
    }

    #[test]
    fn non_secret_taints_still_honor_configured_allowed_rule()
    -> proptest::test_runner::TestCaseResult {
        let policy = allowed_policy(7);
        for taint in [Taint::Clean, Taint::Random, Taint::TimeDependent] {
            let record = policy.evaluate(
                sample_ticket(7),
                PinnedAdmissionPolicy::Unverified,
                b"public-payload",
                taint,
            )?;
            proptest::prop_assert_eq!(record.outcome, DecisionCode::Allowed);
            proptest::prop_assert_eq!(record.layer, PolicyLayer::Live);
            proptest::prop_assert_eq!(record.taint, taint);
        }
        Ok(())
    }

    #[test]
    fn emergency_overlay_precedes_secret_taint_denial() -> proptest::test_runner::TestCaseResult {
        let mut policy = allowed_policy(7);
        policy.activate_emergency_deny();
        let record = policy.evaluate(
            sample_ticket(7),
            PinnedAdmissionPolicy::Unverified,
            b"secret-payload",
            Taint::Secret,
        )?;
        proptest::prop_assert_eq!(record.outcome, DecisionCode::Denied);
        proptest::prop_assert_eq!(record.layer, PolicyLayer::Emergency);
        proptest::prop_assert_eq!(record.emergency_influence, InfluenceState::Active);
        proptest::prop_assert_eq!(record.taint, Taint::Secret);
        Ok(())
    }
}
