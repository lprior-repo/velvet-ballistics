#![forbid(unsafe_code)]

use super::cannot_resume_reason::priority_reason;
use super::{
    MissingRunStateComponents, RecoveredStepState, RecoveryFrameSeed, UnsupportedRecoveryState,
};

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

    #[must_use]
    pub const fn from_unsupported(unsupported: UnsupportedRecoveryState) -> Self {
        Self {
            slot_values: unsupported.slot_values,
            slot_taint: unsupported.slot_taint,
            action_payloads: unsupported.action_payloads,
            pending_actions: unsupported.pending_actions,
            pending_timers: false,
            pending_asks: false,
            workflow_missing: false,
            store_missing: false,
            action_attempts_missing: false,
            admission_missing: false,
            collect_states_missing: false,
            action_contracts_missing: false,
            action_abi_digests_missing: false,
        }
    }

    #[must_use]
    pub fn from_seed(seed: &RecoveryFrameSeed) -> Self {
        let mut state = Self::from_unsupported(seed.unsupported);
        state.pending_actions = state.pending_actions || !seed.pending_actions.is_empty();
        for entry in &seed.steps {
            state.classify_step_state(entry.state);
        }
        state = state.mark_missing_components(MissingRunStateComponents::ALL);
        state
    }

    #[must_use]
    pub const fn mark_missing_components(mut self, components: MissingRunStateComponents) -> Self {
        if components.workflow {
            self.workflow_missing = true;
        }
        if components.store {
            self.store_missing = true;
        }
        if components.action_attempts {
            self.action_attempts_missing = true;
        }
        if components.admission {
            self.admission_missing = true;
        }
        if components.collect_states {
            self.collect_states_missing = true;
        }
        if components.action_contracts {
            self.action_contracts_missing = true;
        }
        if components.action_abi_digests {
            self.action_abi_digests_missing = true;
        }
        self
    }

    #[must_use]
    #[deprecated(
        since = "0.0.0",
        note = "use `mark_missing_components(MissingRunStateComponents::ALL)` instead"
    )]
    pub const fn mark_full_run_state_missing(self) -> Self {
        self.mark_missing_components(MissingRunStateComponents::ALL)
    }

    fn classify_step_state(&mut self, state: RecoveredStepState) {
        match state {
            RecoveredStepState::Waiting => {
                self.pending_timers = true;
            }
            RecoveredStepState::Asking => {
                self.pending_asks = true;
            }
            RecoveredStepState::Running
            | RecoveredStepState::Succeeded
            | RecoveredStepState::Failed => {}
        }
    }

    #[must_use]
    pub const fn is_resumable(self) -> bool {
        !self.slot_values
            && !self.slot_taint
            && !self.action_payloads
            && !self.pending_actions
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

    pub const CANNOT_RESUME_REASONS: [&str; 13] = [
        "slot_values",
        "slot_taint",
        "action_payloads",
        "pending_actions",
        "pending_timers",
        "pending_asks",
        "workflow_missing",
        "store_missing",
        "action_attempts_missing",
        "admission_missing",
        "collect_states_missing",
        "action_contracts_missing",
        "action_abi_digests_missing",
    ];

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
}
