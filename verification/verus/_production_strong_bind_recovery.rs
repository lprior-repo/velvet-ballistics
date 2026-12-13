//   1. `crates/vb_storage/src/recovery/types/errors.rs:3` `use crate::{EventSeq, JournalError};` requires the
//   2. `crates/vb_storage/src/recovery/types/errors.rs:4` `use vb_core::{...};` requires the `vb_core`
//   3. `crates/vb_storage/src/recovery/types/replay.rs:7-14`
//   - `MissingRunStateComponent`         <- crates/vb_storage/src/recovery/types/missing.rs:4-12
//   - `MissingRunStateComponents`        <- crates/vb_storage/src/recovery/types/missing.rs:15-23
//   - `RecoveryCannotResumeState`        <- crates/vb_storage/src/recovery/types/cannot_resume.rs:9-184
//   - `CannotResumeClass`                <- crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:6-20
//   - `priority_class_first_half`        <- crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:23-43
//   - `priority_class_second_half`       <- crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:45-68
//   - `priority_reason`                  <- crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:72-88
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// Mirror of `crates/vb_storage/src/recovery/types/missing.rs:4-12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingRunStateComponent {
    Workflow,
    Store,
    ActionAttempts,
    Admission,
    CollectStates,
    ActionContracts,
    ActionAbiDigests,
}

// Mirror of `crates/vb_storage/src/recovery/types/missing.rs:15-23`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MissingRunStateComponents {
    pub workflow: bool,
    pub store: bool,
    pub action_attempts: bool,
    pub admission: bool,
    pub collect_states: bool,
    pub action_contracts: bool,
    pub action_abi_digests: bool,
}

impl MissingRunStateComponents {
    pub const ALL: Self = Self {
        workflow: true,
        store: true,
        action_attempts: true,
        admission: true,
        collect_states: true,
        action_contracts: true,
        action_abi_digests: true,
    };

    pub const NONE: Self = Self {
        workflow: false,
        store: false,
        action_attempts: false,
        admission: false,
        collect_states: false,
        action_contracts: false,
        action_abi_digests: false,
    };

    #[must_use]
    pub const fn single(component: MissingRunStateComponent) -> Self {
        match component {
            MissingRunStateComponent::Workflow => Self { workflow: true, ..Self::NONE },
            MissingRunStateComponent::Store => Self { store: true, ..Self::NONE },
            MissingRunStateComponent::ActionAttempts => Self {
                action_attempts: true,
                ..Self::NONE
            },
            MissingRunStateComponent::Admission => Self { admission: true, ..Self::NONE },
            MissingRunStateComponent::CollectStates => Self { collect_states: true, ..Self::NONE },
            MissingRunStateComponent::ActionContracts => Self {
                action_contracts: true,
                ..Self::NONE
            },
            MissingRunStateComponent::ActionAbiDigests => Self {
                action_abi_digests: true,
                ..Self::NONE
            },
        }
    }
}

// Mirror of `crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryCannotResumeState {
    pub slot_values: bool,
    pub slot_taint: bool,
    pub action_payloads: bool,
    pub pending_actions: bool,
    pub pending_timers: bool,
    pub pending_asks: bool,
    pub workflow_missing: bool,
    pub store_missing: bool,
    pub action_attempts_missing: bool,
    pub admission_missing: bool,
    pub collect_states_missing: bool,
    pub action_contracts_missing: bool,
    pub action_abi_digests_missing: bool,
}

impl RecoveryCannotResumeState {
    pub const RESUMABLE: Self = Self {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
        pending_timers: false,
        pending_asks: false,
        workflow_missing: false,
        store_missing: false,
        action_attempts_missing: false,
        admission_missing: false,
        collect_states_missing: false,
        action_contracts_missing: false,
        action_abi_digests_missing: false,
    };

    // Mirror of `crates/vb_storage/src/recovery/types/cannot_resume.rs:73-96`.
    #[must_use]
    pub const fn mark_missing_components(self, components: MissingRunStateComponents) -> Self {
        Self {
            workflow_missing: self.workflow_missing || components.workflow,
            store_missing: self.store_missing || components.store,
            action_attempts_missing: self.action_attempts_missing || components.action_attempts,
            admission_missing: self.admission_missing || components.admission,
            collect_states_missing: self.collect_states_missing || components.collect_states,
            action_contracts_missing: self.action_contracts_missing || components.action_contracts,
            action_abi_digests_missing: self.action_abi_digests_missing
                || components.action_abi_digests,
            slot_values: self.slot_values,
            slot_taint: self.slot_taint,
            action_payloads: self.action_payloads,
            pending_actions: self.pending_actions,
            pending_timers: self.pending_timers,
            pending_asks: self.pending_asks,
        }
    }

    // Mirror of `crates/vb_storage/src/recovery/types/cannot_resume.rs:122-136`.
    #[must_use]
    pub const fn is_resumable(self) -> bool {
        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions
            && !self.pending_timers && !self.pending_asks && !self.workflow_missing
            && !self.store_missing && !self.action_attempts_missing && !self.admission_missing
            && !self.collect_states_missing && !self.action_contracts_missing
            && !self.action_abi_digests_missing
    }

    // Mirror of `crates/vb_storage/src/recovery/types/cannot_resume.rs:155-172`.
    #[must_use]
    pub const fn flag_at(self, i: usize) -> bool {
        match i {
            0 => self.slot_values,
            1 => self.slot_taint,
            2 => self.action_payloads,
            3 => self.pending_actions,
            4 => self.pending_timers,
            5 => self.pending_asks,
            6 => self.workflow_missing,
            7 => self.store_missing,
            8 => self.action_attempts_missing,
            9 => self.admission_missing,
            10 => self.collect_states_missing,
            11 => self.action_contracts_missing,
            12 => self.action_abi_digests_missing,
            _ => false,
        }
    }

    // Mirror of `crates/vb_storage/src/recovery/types/cannot_resume.rs:175-183`.
    #[must_use]
    pub const fn unsupported_reason(self) -> &'static str {
        match self.priority_class_first_half() {
            Some(class) => priority_reason(class),
            None => match self.priority_class_second_half() {
                Some(class) => priority_reason(class),
                None => "resumable",
            },
        }
    }

    // `crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:23-43`.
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

    // `crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:45-68`.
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

// Mirror of `crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:6-20`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CannotResumeClass {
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

// Mirror of `crates/vb_storage/src/recovery/types/cannot_resume_reason.rs:72-88`.
#[must_use]
pub const fn priority_reason(class: CannotResumeClass) -> &'static str {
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

pub open spec fn spec_single(component: MissingRunStateComponent) -> MissingRunStateComponents {
    MissingRunStateComponents {
        workflow: component matches MissingRunStateComponent::Workflow,
        store: component matches MissingRunStateComponent::Store,
        action_attempts: component matches MissingRunStateComponent::ActionAttempts,
        admission: component matches MissingRunStateComponent::Admission,
        collect_states: component matches MissingRunStateComponent::CollectStates,
        action_contracts: component matches MissingRunStateComponent::ActionContracts,
        action_abi_digests: component matches MissingRunStateComponent::ActionAbiDigests,
    }
}

pub open spec fn spec_mark_missing_components(
    state: RecoveryCannotResumeState,
    components: MissingRunStateComponents,
) -> RecoveryCannotResumeState {
    RecoveryCannotResumeState {
        workflow_missing: state.workflow_missing || components.workflow,
        store_missing: state.store_missing || components.store,
        action_attempts_missing: state.action_attempts_missing || components.action_attempts,
        admission_missing: state.admission_missing || components.admission,
        collect_states_missing: state.collect_states_missing || components.collect_states,
        action_contracts_missing: state.action_contracts_missing || components.action_contracts,
        action_abi_digests_missing: state.action_abi_digests_missing
            || components.action_abi_digests,
        slot_values: state.slot_values,
        slot_taint: state.slot_taint,
        action_payloads: state.action_payloads,
        pending_actions: state.pending_actions,
        pending_timers: state.pending_timers,
        pending_asks: state.pending_asks,
    }
}

pub open spec fn spec_priority_class_first_half(state: RecoveryCannotResumeState) -> Option<
    CannotResumeClass,
> {
    if state.slot_values {
        Some(CannotResumeClass::SlotValues)
    } else if state.slot_taint {
        Some(CannotResumeClass::SlotTaint)
    } else if state.action_payloads {
        Some(CannotResumeClass::ActionPayloads)
    } else if state.pending_actions {
        Some(CannotResumeClass::PendingActions)
    } else if state.pending_timers {
        Some(CannotResumeClass::PendingTimers)
    } else if state.pending_asks {
        Some(CannotResumeClass::PendingAsks)
    } else {
        None
    }
}

pub open spec fn spec_priority_class_second_half(state: RecoveryCannotResumeState) -> Option<
    CannotResumeClass,
> {
    if state.workflow_missing {
        Some(CannotResumeClass::WorkflowMissing)
    } else if state.store_missing {
        Some(CannotResumeClass::StoreMissing)
    } else if state.action_attempts_missing {
        Some(CannotResumeClass::ActionAttemptsMissing)
    } else if state.admission_missing {
        Some(CannotResumeClass::AdmissionMissing)
    } else if state.collect_states_missing {
        Some(CannotResumeClass::CollectStatesMissing)
    } else if state.action_contracts_missing {
        Some(CannotResumeClass::ActionContractsMissing)
    } else if state.action_abi_digests_missing {
        Some(CannotResumeClass::ActionAbiDigestsMissing)
    } else {
        None
    }
}

pub open spec fn spec_priority_reason_strong(class: CannotResumeClass) -> &'static str {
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

pub open spec fn spec_unsupported_reason_strong(state: RecoveryCannotResumeState) -> &'static str {
    match spec_priority_class_first_half(state) {
        Some(class) => spec_priority_reason_strong(class),
        None => match spec_priority_class_second_half(state) {
            Some(class) => spec_priority_reason_strong(class),
            None => "resumable",
        },
    }
}

pub open spec fn spec_is_resumable_strong(state: RecoveryCannotResumeState) -> bool {
    !state.slot_values && !state.slot_taint && !state.action_payloads && !state.pending_actions
        && !state.pending_timers && !state.pending_asks && !state.workflow_missing
        && !state.store_missing && !state.action_attempts_missing && !state.admission_missing
        && !state.collect_states_missing && !state.action_contracts_missing
        && !state.action_abi_digests_missing
}

}
