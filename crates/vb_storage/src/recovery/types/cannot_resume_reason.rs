#![forbid(unsafe_code)]

use super::RecoveryCannotResumeState;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum CannotResumeClass {
    SlotValues,
    SlotTaint,
    ActionPayloads,
    PendingActions,
    PendingTimers,
    PendingAsks,
    WorkflowMissing,
    StoreMissing,
    ActionAttemptsMissing,
    AdmissionMissing,
    CollectStatesMissing,
    ActionContractsMissing,
    ActionAbiDigestsMissing,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl RecoveryCannotResumeState {
    /// The first thing that stops a run from being resumed, in the order of the enum.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == (if self.slot_values { Some(CannotResumeClass::SlotValues) }
        else if self.slot_taint { Some(CannotResumeClass::SlotTaint) }
        else if self.action_payloads { Some(CannotResumeClass::ActionPayloads) }
        else if self.pending_actions { Some(CannotResumeClass::PendingActions) }
        else if self.pending_timers { Some(CannotResumeClass::PendingTimers) }
        else if self.pending_asks { Some(CannotResumeClass::PendingAsks) }
        else if self.workflow_missing { Some(CannotResumeClass::WorkflowMissing) }
        else if self.store_missing { Some(CannotResumeClass::StoreMissing) }
        else if self.action_attempts_missing { Some(CannotResumeClass::ActionAttemptsMissing) }
        else if self.admission_missing { Some(CannotResumeClass::AdmissionMissing) }
        else if self.collect_states_missing { Some(CannotResumeClass::CollectStatesMissing) }
        else if self.action_contracts_missing { Some(CannotResumeClass::ActionContractsMissing) }
        else if self.action_abi_digests_missing { Some(CannotResumeClass::ActionAbiDigestsMissing) }
        else { None }),
    ))]
    pub(crate) const fn priority_class(self) -> Option<CannotResumeClass> {
        match self.priority_class_first_half() {
            None => self.priority_class_second_half(),
            found => found,
        }
    }

    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == (if self.slot_values { Some(CannotResumeClass::SlotValues) }
        else if self.slot_taint { Some(CannotResumeClass::SlotTaint) }
        else if self.action_payloads { Some(CannotResumeClass::ActionPayloads) }
        else if self.pending_actions { Some(CannotResumeClass::PendingActions) }
        else if self.pending_timers { Some(CannotResumeClass::PendingTimers) }
        else if self.pending_asks { Some(CannotResumeClass::PendingAsks) }
        else { None }),
    ))]
    const fn priority_class_first_half(self) -> Option<CannotResumeClass> {
        if self.slot_values {
            return Some(CannotResumeClass::SlotValues);
        }
        if self.slot_taint {
            return Some(CannotResumeClass::SlotTaint);
        }
        if self.action_payloads {
            return Some(CannotResumeClass::ActionPayloads);
        }
        if self.pending_actions {
            return Some(CannotResumeClass::PendingActions);
        }
        if self.pending_timers {
            return Some(CannotResumeClass::PendingTimers);
        }
        if self.pending_asks {
            return Some(CannotResumeClass::PendingAsks);
        }
        None
    }

    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == (if self.workflow_missing { Some(CannotResumeClass::WorkflowMissing) }
        else if self.store_missing { Some(CannotResumeClass::StoreMissing) }
        else if self.action_attempts_missing { Some(CannotResumeClass::ActionAttemptsMissing) }
        else if self.admission_missing { Some(CannotResumeClass::AdmissionMissing) }
        else if self.collect_states_missing { Some(CannotResumeClass::CollectStatesMissing) }
        else if self.action_contracts_missing { Some(CannotResumeClass::ActionContractsMissing) }
        else if self.action_abi_digests_missing { Some(CannotResumeClass::ActionAbiDigestsMissing) }
        else { None }),
    ))]
    const fn priority_class_second_half(self) -> Option<CannotResumeClass> {
        if self.workflow_missing {
            return Some(CannotResumeClass::WorkflowMissing);
        }
        if self.store_missing {
            return Some(CannotResumeClass::StoreMissing);
        }
        if self.action_attempts_missing {
            return Some(CannotResumeClass::ActionAttemptsMissing);
        }
        if self.admission_missing {
            return Some(CannotResumeClass::AdmissionMissing);
        }
        if self.collect_states_missing {
            return Some(CannotResumeClass::CollectStatesMissing);
        }
        if self.action_contracts_missing {
            return Some(CannotResumeClass::ActionContractsMissing);
        }
        if self.action_abi_digests_missing {
            return Some(CannotResumeClass::ActionAbiDigestsMissing);
        }
        None
    }
}

#[must_use]
pub(crate) const fn priority_reason(class: CannotResumeClass) -> &'static str {
    match class {
        CannotResumeClass::SlotValues => "slot_values",
        CannotResumeClass::SlotTaint => "slot_taint",
        CannotResumeClass::ActionPayloads => "action_payloads",
        CannotResumeClass::PendingActions => "pending_actions",
        CannotResumeClass::PendingTimers => "pending_timers",
        CannotResumeClass::PendingAsks => "pending_asks",
        CannotResumeClass::WorkflowMissing => "workflow_missing",
        CannotResumeClass::StoreMissing => "store_missing",
        CannotResumeClass::ActionAttemptsMissing => "action_attempts_missing",
        CannotResumeClass::AdmissionMissing => "admission_missing",
        CannotResumeClass::CollectStatesMissing => "collect_states_missing",
        CannotResumeClass::ActionContractsMissing => "action_contracts_missing",
        CannotResumeClass::ActionAbiDigestsMissing => "action_abi_digests_missing",
    }
}
