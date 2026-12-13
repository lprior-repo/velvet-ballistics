//   - `UnsupportedRecoveryState`         <- crates/vb_storage/src/recovery/types/unsupported.rs:8-13
//   - `RecoveryCannotResumeState`        <- crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23
//   - `RecoveredStepState`               <- crates/vb_storage/src/recovery/types/recovered.rs:7-13
//   - `RecoveredStepEntry`               <- crates/vb_storage/src/recovery/types/recovered.rs:16-19
//   - `RecoveredSlotEntry`               <- crates/vb_storage/src/recovery/types/recovered.rs:22-26
//   - `RecoveredPendingAction`           <- crates/vb_storage/src/recovery/types/recovered.rs:29-32
//   - `RecoveryTerminalState`            <- crates/vb_storage/src/recovery/types/runtime.rs:6-13
//   - `RecoveryRuntimeSummary`           <- crates/vb_storage/src/recovery/types/runtime.rs:15-28
//   - `RecoveryHydration`                <- crates/vb_storage/src/recovery/types/hydration.rs:7-32
//   - `RecoveryFrameSeedProduct`         <- crates/vb_storage/src/recovery/types/hydration.rs:42-45
// Production `crates/vb_storage/src/recovery/types/hydration.rs:42-45`
//   - `DigestPair` / ActionAbiDigest..   <- crates/vb_storage/src/recovery/types/digests.rs:6-116
//   - `DigestCheck`                      <- crates/vb_storage/src/recovery/types/digest_check.rs:5-9
//   - Decision fns                       <- crates/vb_storage/src/recovery/recover.rs:10-143
//                                            + crates/vb_storage/src/recovery/hydrate/mod.rs:35-57
//                                            + crates/vb_runtime/src/recovery/product.rs:36-41
//                                            + crates/vb_runtime/src/recovery.rs:118-120
// DRIFT POLICY: `crates/vb_storage/src/recovery/types/hydration.rs:34-109`
//   - `UnsupportedRecoveryState`         <- crates/vb_storage/src/recovery/types/unsupported.rs:8-13
//   - `RecoveryCannotResumeState`        <- crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23
//   - `RecoveredStepState`               <- crates/vb_storage/src/recovery/types/recovered.rs:7-13
//   - `RecoveredStepEntry`               <- crates/vb_storage/src/recovery/types/recovered.rs:16-19
//   - `RecoveredSlotEntry`               <- crates/vb_storage/src/recovery/types/recovered.rs:22-26
//   - `RecoveredPendingAction`           <- crates/vb_storage/src/recovery/types/recovered.rs:29-32
//   - `RecoveryTerminalState`            <- crates/vb_storage/src/recovery/types/runtime.rs:6-13
//   - `RecoveryRuntimeSummary`           <- crates/vb_storage/src/recovery/types/runtime.rs:15-28
//   - `RecoveryHydration`                <- crates/vb_storage/src/recovery/types/hydration.rs:7-32
//   - `RecoveryFrameSeedProduct`         <- crates/vb_storage/src/recovery/types/hydration.rs:34-109
//   - `DigestPair` / ActionAbiDigest..   <- crates/vb_storage/src/recovery/types/digests.rs:6-116
//   - `DigestCheck`                      <- crates/vb_storage/src/recovery/types/digest_check.rs:5-9
//   - Decision fns                       <- crates/vb_storage/src/recovery/recover.rs:10-143
//                                            + crates/vb_storage/src/recovery/hydrate/mod.rs:35-57
//                                            + crates/vb_runtime/src/recovery/product.rs:36-41
//                                            + crates/vb_runtime/src/recovery.rs:118-120
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// `crates/vb_storage/src/recovery/types/unsupported.rs:8-13`. The stub is a
#[derive(Clone, Copy)]
pub struct UnsupportedRecoveryStateStub {
    // Mirror of production `slot_values: bool` at types/unsupported.rs:9.
    pub slot_values: bool,
    // Mirror of production `slot_taint: bool` at types/unsupported.rs:10.
    pub slot_taint: bool,
    // Mirror of production `action_payloads: bool` at types/unsupported.rs:11.
    pub action_payloads: bool,
    // Mirror of production `pending_actions: bool` at types/unsupported.rs:12.
    pub pending_actions: bool,
}

impl UnsupportedRecoveryStateStub {
    // `crates/vb_storage/src/recovery/types/unsupported.rs:53-55`. Body is
    #[verifier::external]
    pub fn is_fully_supported_stub(self) -> bool {
        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions
    }
}

// `crates/vb_storage/src/recovery/types/cannot_resume.rs:9-23`.
#[derive(Clone, Copy)]
pub struct RecoveryCannotResumeStateStub {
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

impl RecoveryCannotResumeStateStub {
    // decision at `crates/vb_storage/src/recovery/types/cannot_resume.rs:122-136`.
    #[verifier::external]
    pub fn is_resumable_stub(self) -> bool {
        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions
            && !self.pending_timers && !self.pending_asks && !self.workflow_missing
            && !self.store_missing && !self.action_attempts_missing && !self.admission_missing
            && !self.collect_states_missing && !self.action_contracts_missing
            && !self.action_abi_digests_missing
    }
}

// the product split at `crates/vb_storage/src/recovery/types/hydration.rs:34-109`.
#[derive(Clone, Copy)]
pub struct RecoveryFrameSeed;

#[derive(Clone, Copy)]
pub struct NonResumableRecoveryFrameSeedProduct {
    pub seed: RecoveryFrameSeed,
    pub cannot_resume: RecoveryCannotResumeStateStub,
}

#[derive(Clone, Copy)]
pub struct ResumableRecoveryFrameSeedProduct {
    pub seed: RecoveryFrameSeed,
}

#[derive(Clone, Copy)]
pub enum RecoveryFrameSeedProduct {
    CannotResume(NonResumableRecoveryFrameSeedProduct),
    Resumable(ResumableRecoveryFrameSeedProduct),
}

// at `crates/vb_storage/src/recovery/types/cannot_resume.rs:122-136`. Production body checks
#[verifier::external]
pub fn reject_unsupported_stub(state: RecoveryCannotResumeStateStub) -> bool {
    state.is_resumable_stub()
}

}
