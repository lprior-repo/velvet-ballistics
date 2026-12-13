#![forbid(unsafe_code)]

use crate::action::ActionTicket;
use crate::ids::ActionId;
use crate::value::Taint;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct PolicyDigest([u8; 32]);

impl PolicyDigest {
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    #[must_use]
    pub const fn as_bytes(self) -> [u8; 32] {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum DecisionCode {
    Allowed = 0,
    Denied = 1,
    Suspended = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u8)]
pub enum PolicyLayer {
    Live = 0,
    Admission = 1,
    Emergency = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinnedAdmissionPolicy {
    Artifact(PolicyDigest),
    Unverified,
}

#[must_use]
pub fn encode_taint_canonical(taint: Taint) -> Option<u8> {
    match taint {
        Taint::Clean => Some(0),
        Taint::DerivedFromSecret => Some(1),
        Taint::Secret => Some(2),
        Taint::Random => Some(3),
        Taint::TimeDependent => Some(4),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyRule {
    pub action: ActionId,
    pub code: DecisionCode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurrentLivePolicy {
    Unconfigured,
    Configured {
        digest: PolicyDigest,
        rule: PolicyRule,
    },
}

impl CurrentLivePolicy {
    #[must_use]
    pub fn digest(&self) -> Option<PolicyDigest> {
        match self {
            Self::Unconfigured => None,
            Self::Configured { digest, .. } => Some(*digest),
        }
    }

    #[must_use]
    pub fn rule(&self) -> Option<PolicyRule> {
        match self {
            Self::Unconfigured => None,
            Self::Configured { rule, .. } => Some(*rule),
        }
    }

    #[must_use]
    pub fn identity(&self) -> CurrentPolicyIdentity {
        match self {
            Self::Unconfigured => CurrentPolicyIdentity::Unconfigured,
            Self::Configured { digest, .. } => {
                CurrentPolicyIdentity::Configured { digest: *digest }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurrentPolicyIdentity {
    Unconfigured,
    Configured { digest: PolicyDigest },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InfluenceState {
    NotEvaluated,
    Inactive,
    Active,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionRecord {
    pub ticket: ActionTicket,
    pub admission: PinnedAdmissionPolicy,
    pub current_live: CurrentPolicyIdentity,
    pub input_digest: PolicyDigest,
    pub taint: Taint,
    pub outcome: DecisionCode,
    pub layer: PolicyLayer,
    pub emergency_influence: InfluenceState,
    pub compat_influence: InfluenceState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RuntimePolicy {
    Strict,
    Journaled,
    Relaxed,
}

#[cfg(test)]
mod tests {
    use super::RuntimePolicy;

    #[test]
    fn policy_variants_are_distinct() {
        assert_ne!(RuntimePolicy::Strict, RuntimePolicy::Journaled);
        assert_ne!(RuntimePolicy::Strict, RuntimePolicy::Relaxed);
        assert_ne!(RuntimePolicy::Journaled, RuntimePolicy::Relaxed);
    }

    #[test]
    fn policy_copy_semantics_preserve_equality() {
        let a = RuntimePolicy::Strict;
        let b = a;
        assert_eq!(a, b, "copy must preserve equality");
    }

    #[test]
    fn policy_strict_is_not_journaled() {
        assert_ne!(RuntimePolicy::Strict, RuntimePolicy::Journaled);
    }

    #[test]
    fn policy_strict_is_not_relaxed() {
        assert_ne!(RuntimePolicy::Strict, RuntimePolicy::Relaxed);
    }

    #[test]
    fn policy_journaled_is_not_relaxed() {
        assert_ne!(RuntimePolicy::Journaled, RuntimePolicy::Relaxed);
    }

    #[test]
    fn policy_debug_output_contains_variant_name() {
        let formatted = format!("{:?}", RuntimePolicy::Strict);
        assert!(
            formatted.contains("Strict"),
            "debug output must contain variant name: {formatted}"
        );
    }

    #[test]
    fn policy_clone_produces_equal_value() {
        let original = RuntimePolicy::Journaled;
        let cloned = original.clone();
        assert_eq!(original, cloned, "clone must produce equal value");
    }
}

#[cfg(test)]
#[path = "policy/new_tests.rs"]
mod new_tests;
