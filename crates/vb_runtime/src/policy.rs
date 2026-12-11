#![forbid(unsafe_code)]
//! Actor-owned pure live policy evaluator.
//!
//! Runtime evaluation of action tickets against live policy configuration,
//! with pinned admission policy and emergency overlay.
//!
//! Plain owned state with no interior mutability, Arc, Mutex, or atomics.
//! Configuration is applied via `configure`. Emergency deny is monotonic
//! once activated.
//!
//! Produces immutable decision records that retain full identity information
//! but cannot mint new effect authority.

use crate::RuntimeResult;
use vb_core::action::ActionTicket;
use vb_core::policy::{
    CurrentLivePolicy, DecisionCode, DecisionRecord, InfluenceState, PinnedAdmissionPolicy,
    PolicyDigest, PolicyLayer, PolicyRule,
};
use vb_core::value::Taint;

mod digest;
use digest::compute_input_digest;

/// Live policy evaluator maintaining live configuration and emergency
/// overlay state.
///
/// Owned by a single actor. Constructor takes no admission pin — that is
/// supplied per-run to `evaluate`.
pub struct LivePolicy {
    /// Current live policy configuration.
    current_live: CurrentLivePolicy,
    /// Whether emergency deny overlay is active (monotonic).
    emergency_deny_active: bool,
}

impl Default for LivePolicy {
    fn default() -> Self {
        Self::new()
    }
}

impl LivePolicy {
    /// Creates a new live policy evaluator.
    ///
    /// Initializes with Unconfigured live policy and inactive overlay.
    #[must_use]
    pub fn new() -> Self {
        Self {
            current_live: CurrentLivePolicy::Unconfigured,
            emergency_deny_active: false,
        }
    }

    /// Returns the current live policy configuration.
    #[must_use]
    pub fn live(&self) -> &CurrentLivePolicy {
        &self.current_live
    }

    /// Returns whether emergency deny overlay is active.
    #[must_use]
    pub fn emergency_active(&self) -> bool {
        self.emergency_deny_active
    }

    /// Configures the live policy with a verified artifact and rule.
    pub fn configure(&mut self, digest: PolicyDigest, rule: PolicyRule) {
        self.current_live = CurrentLivePolicy::Configured { digest, rule };
    }

    /// Activates the emergency deny overlay.
    ///
    /// Monotonic: once active, remains active for the lifetime of this
    /// evaluator. No clear/reset API.
    pub fn activate_emergency_deny(&mut self) {
        self.emergency_deny_active = true;
    }

    /// Evaluates an action ticket against live policy.
    ///
    /// # Arguments
    /// - `ticket`: the action ticket to evaluate (full 8-field identity)
    /// - `pinned_admission`: the pinned admission policy for this run
    /// - `input_bytes`: canonical value bytes of the action input
    /// - `taint`: taint level of the action input
    ///
    /// # Evaluation logic
    /// - Emergency overlay active → Denied at Emergency layer
    /// - Secret or secret-derived input taint → Denied at Live layer (fail-closed)
    /// - Policy unconfigured → Denied at Live layer
    /// - Matching rule → rule's code at Live layer
    /// - Non-matching rule → Denied at Live layer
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
    fn secret_and_derived_secret_taints_are_denied_even_with_allowed_rule() -> RuntimeResult<()> {
        let policy = allowed_policy(7);
        for taint in [Taint::Secret, Taint::DerivedFromSecret] {
            let record = policy.evaluate(
                sample_ticket(7),
                PinnedAdmissionPolicy::Unverified,
                b"secret-payload",
                taint,
            )?;
            assert_eq!(record.outcome, DecisionCode::Denied);
            assert_eq!(record.layer, PolicyLayer::Live);
            assert_eq!(record.emergency_influence, InfluenceState::Inactive);
            assert_eq!(record.taint, taint);
        }
        Ok(())
    }

    #[test]
    fn non_secret_taints_still_honor_configured_allowed_rule() -> RuntimeResult<()> {
        let policy = allowed_policy(7);
        for taint in [Taint::Clean, Taint::Random, Taint::TimeDependent] {
            let record = policy.evaluate(
                sample_ticket(7),
                PinnedAdmissionPolicy::Unverified,
                b"public-payload",
                taint,
            )?;
            assert_eq!(record.outcome, DecisionCode::Allowed);
            assert_eq!(record.layer, PolicyLayer::Live);
            assert_eq!(record.taint, taint);
        }
        Ok(())
    }

    #[test]
    fn emergency_overlay_precedes_secret_taint_denial() -> RuntimeResult<()> {
        let mut policy = allowed_policy(7);
        policy.activate_emergency_deny();
        let record = policy.evaluate(
            sample_ticket(7),
            PinnedAdmissionPolicy::Unverified,
            b"secret-payload",
            Taint::Secret,
        )?;
        assert_eq!(record.outcome, DecisionCode::Denied);
        assert_eq!(record.layer, PolicyLayer::Emergency);
        assert_eq!(record.emergency_influence, InfluenceState::Active);
        assert_eq!(record.taint, Taint::Secret);
        Ok(())
    }
}
