#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub struct UnsupportedRecoveryState {
    pub slot_values: bool,
    pub slot_taint: bool,
    pub action_payloads: bool,
    pub pending_actions: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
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

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl RecoveryCannotResumeState {
    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == !(self.slot_values || self.slot_taint || self.action_payloads
            || self.pending_actions || self.pending_timers || self.pending_asks
            || self.workflow_missing || self.store_missing || self.action_attempts_missing
            || self.admission_missing || self.collect_states_missing
            || self.action_contracts_missing || self.action_abi_digests_missing),
    ))]
    pub const fn is_resumable(self) -> bool {
        UnsupportedRecoveryState {
            slot_values: self.slot_values,
            slot_taint: self.slot_taint,
            action_payloads: self.action_payloads,
            pending_actions: self.pending_actions,
        }
        .is_fully_supported()
            && !self.pending_timers
            && !self.pending_asks
            && !self.workflow_missing
            && !self.store_missing
            && !self.action_attempts_missing
            && !self.admission_missing
            && !self.collect_states_missing
            && !self.action_contracts_missing
            && !self.action_abi_digests_missing
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl UnsupportedRecoveryState {
    pub const SUPPORTED: Self = Self {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
    };

    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        !out.slot_values,
        out.slot_taint,
        !out.action_payloads,
        !out.pending_actions,
    ))]
    pub const fn event_slot_taint_unsupported() -> Self {
        Self {
            slot_taint: true,
            ..Self::SUPPORTED
        }
    }

    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out.slot_values,
        !out.slot_taint,
        !out.action_payloads,
        !out.pending_actions,
    ))]
    pub const fn slot_values_unsupported() -> Self {
        Self {
            slot_values: true,
            ..Self::SUPPORTED
        }
    }

    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        !out.slot_values,
        !out.slot_taint,
        !out.action_payloads,
        out.pending_actions,
    ))]
    pub const fn pending_actions_unsupported() -> Self {
        Self {
            pending_actions: true,
            ..Self::SUPPORTED
        }
    }

    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out.slot_values == (self.slot_values || other.slot_values),
        out.slot_taint == (self.slot_taint || other.slot_taint),
        out.action_payloads == (self.action_payloads || other.action_payloads),
        out.pending_actions == (self.pending_actions || other.pending_actions),
    ))]
    pub const fn union(self, other: Self) -> Self {
        Self {
            slot_values: self.slot_values || other.slot_values,
            slot_taint: self.slot_taint || other.slot_taint,
            action_payloads: self.action_payloads || other.action_payloads,
            pending_actions: self.pending_actions || other.pending_actions,
        }
    }

    #[must_use]
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
        out == (!self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions),
    ))]
    pub const fn is_fully_supported(self) -> bool {
        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions
    }

    #[must_use]
    pub const fn union_matches_flags(self, other: Self, union: Self) -> bool {
        union.slot_values == (self.slot_values || other.slot_values)
            && union.slot_taint == (self.slot_taint || other.slot_taint)
            && union.action_payloads == (self.action_payloads || other.action_payloads)
            && union.pending_actions == (self.pending_actions || other.pending_actions)
    }
}
