use super::{ApproverRole, GateDigest, GateId, RiskClass, SeparationOfDuties};
use crate::ids::{ActionId, RunId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualGate {
    pub id: GateId,
    pub run: RunId,
    pub action: ActionId,
    pub risk: RiskClass,
    pub compensatable: bool,
    pub required_role: ApproverRole,
    pub separation_of_duties: SeparationOfDuties,
    pub evidence_bundle_digest: GateDigest,
    pub prompt_digest: GateDigest,
    pub timeout_ms: u64,
    pub escalation_policy_digest: GateDigest,
    pub break_glass_allowed: bool,
    pub approval_reason_required: bool,
}

impl ManualGate {
    #[must_use]
    pub const fn deadline_ms(&self, opened_at_ms: u64) -> Option<u64> {
        match opened_at_ms.checked_add(self.timeout_ms) {
            Some(deadline) => Some(deadline),
            None => None,
        }
    }

    #[must_use]
    pub const fn separation_applies(&self) -> bool {
        super::separation_applies(
            matches!(self.risk, RiskClass::High),
            matches!(
                self.separation_of_duties,
                SeparationOfDuties::DistinctFromRequester
            ),
        )
    }

    #[must_use]
    pub const fn evidence_display_required(&self) -> bool {
        super::gate_identity::display(matches!(self.risk, RiskClass::High), self.compensatable)
    }

    #[must_use]
    pub fn is_structurally_valid(&self) -> bool {
        super::gate_identity::identified(
            self.id.get() != 0,
            self.run.get() != 0,
            self.action.get() != 0,
            self.required_role.is_valid(),
        )
    }
}
