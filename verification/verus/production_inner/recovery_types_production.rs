// DRIFT POLICY: `crates/vb_storage/src/recovery/types/mod.rs:1-36`
//      Failed)                                  <- types/runtime.rs:8-13
//      suspensions, slots_written, terminal)    <- types/runtime.rs:16-28
//      FrameSeed)                                <- types/hydration.rs:5-10
//      Succeeded, Failed, Waiting, Asking)      <- types/recovered.rs:5-13
//      action_payloads, pending_actions)       <- types/unsupported.rs:3-13
//                                                <- types/unsupported.rs:12-16
//                                                <- types/unsupported.rs:43-49
//                                                <- types/unsupported.rs:53-55
// `crates/vb_storage/src/recovery/types/runtime.rs:8-28, crates/vb_storage/src/recovery/types/hydration.rs:5-10, crates/vb_storage/src/recovery/types/recovered.rs:5-13, crates/vb_storage/src/recovery/types/unsupported.rs:3-13` for the
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// Mirror of `RunId(u64)` at `crates/vb_core/src/ids/mod.rs:59`.
#[derive(Clone, Copy)]
pub struct StubRunId(pub u64);

// Mirror of `SlotIdx(u16)` at `crates/vb_core/src/ids/mod.rs:50`.
#[derive(Clone, Copy)]
pub struct StubSlotIdx(pub u16);

// Mirror of `StepIdx(u16)` at `crates/vb_core/src/ids/mod.rs:49`.
#[derive(Clone, Copy)]
pub struct StubStepIdx(pub u16);

// Mirror of `EventSeq(u64)` at `crates/vb_core/src/ids/mod.rs:60`.
#[derive(Clone, Copy)]
pub struct StubEventSeq(pub u64);

// Mirror of `WorkflowDigest([u8;32])` at `crates/vb_core/src/ids/parts/chunk_001_custom_types.rs:193`.
#[derive(Clone, Copy)]
pub struct StubWorkflowDigest(pub u64);

// RecoveryTerminalState stub — types/runtime.rs:8-13
// `crates/vb_storage/src/recovery/types/runtime.rs:8-13`. The closed variant
#[derive(Clone, Copy)]
pub enum RecoveryTerminalStateStub {
    Cancelled,
    Killed,
    Finished { result: StubSlotIdx },
    Failed,
}

// RecoveredStepState stub — types/recovered.rs:5-13
// `crates/vb_storage/src/recovery/types/recovered.rs:5-13`. The closed
#[derive(Clone, Copy)]
pub enum RecoveredStepStateStub {
    Running,
    Succeeded,
    Failed,
    Waiting,
    Asking,
}

// RecoveryRuntimeSummary stub — types/runtime.rs:16-28
// `crates/vb_storage/src/recovery/types/runtime.rs:16-28`. All fields
#[derive(Clone, Copy)]
pub struct RecoveryRuntimeSummaryStub {
    pub run: StubRunId,
    pub first_seq: StubEventSeq,
    pub last_seq: StubEventSeq,
    pub workflow: Option<StubWorkflowDigest>,
    pub steps_started: u64,
    pub steps_succeeded: u64,
    pub actions_scheduled: u64,
    pub actions_resolved: u64,
    pub suspensions: u64,
    pub slots_written: u64,
    pub terminal: Option<RecoveryTerminalStateStub>,
}

// RecoveryFrameSeed stub — types/seed.rs:15+ (minimal)
#[derive(Clone, Copy)]
pub struct RecoveryFrameSeedStub {
    pub summary: RecoveryRuntimeSummaryStub,
    pub first_step: StubStepIdx,
    pub step_count: u16,
    pub slot_count: u16,
    pub pc: u64,
}

// RecoveryHydration stub — types/hydration.rs:5-8
// `crates/vb_storage/src/recovery/types/hydration.rs:5-8`. The closed
#[derive(Clone, Copy)]
pub enum RecoveryHydrationStub {
    Summary(RecoveryRuntimeSummaryStub),
    FrameSeed(RecoveryFrameSeedStub),
}

impl RecoveryHydrationStub {
    // `crates/vb_storage/src/recovery/types/hydration.rs:23-29`. Production
    #[verifier::external]
    pub fn summary(&self) -> RecoveryRuntimeSummaryStub {
        match *self {
            Self::Summary(s) => s,
            Self::FrameSeed(seed) => seed.summary,
        }
    }
}

// UnsupportedRecoveryState stub — types/unsupported.rs:3-13
// `crates/vb_storage/src/recovery/types/unsupported.rs:3-13`. All four fields
#[derive(Clone, Copy)]
pub struct UnsupportedRecoveryStateStub {
    // Mirror of `slot_values: bool` at types/unsupported.rs:9.
    pub slot_values: bool,
    // Mirror of `slot_taint: bool` at types/unsupported.rs:10.
    pub slot_taint: bool,
    // Mirror of `action_payloads: bool` at types/unsupported.rs:11.
    pub action_payloads: bool,
    // Mirror of `pending_actions: bool` at types/unsupported.rs:12.
    pub pending_actions: bool,
}

impl UnsupportedRecoveryStateStub {
    // `crates/vb_storage/src/recovery/types/unsupported.rs:12-16`.
    pub const SUPPORTED: Self = Self {
        slot_values: false,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
    };

    // `crates/vb_storage/src/recovery/types/unsupported.rs:43-49`. Body:
    #[verifier::external]
    pub const fn union(self, other: Self) -> Self {
        Self {
            slot_values: self.slot_values || other.slot_values,
            slot_taint: self.slot_taint || other.slot_taint,
            action_payloads: self.action_payloads || other.action_payloads,
            pending_actions: self.pending_actions || other.pending_actions,
        }
    }

    // at `crates/vb_storage/src/recovery/types/unsupported.rs:53-55`.
    #[verifier::external]
    pub const fn is_fully_supported(self) -> bool {
        !self.slot_values && !self.slot_taint && !self.action_payloads && !self.pending_actions
    }
}

#[verifier::external]
fn prod_items_drift_check(
    term: RecoveryTerminalStateStub,
    summ: RecoveryRuntimeSummaryStub,
    step: RecoveredStepStateStub,
    hyd: RecoveryHydrationStub,
    unsup_a: UnsupportedRecoveryStateStub,
    unsup_b: UnsupportedRecoveryStateStub,
) {
    let _t1 = RecoveryTerminalStateStub::Cancelled;
    let _t2 = RecoveryTerminalStateStub::Killed;
    let _t3 = RecoveryTerminalStateStub::Finished { result: StubSlotIdx(0) };
    let _t4 = RecoveryTerminalStateStub::Failed;
    let _ = term;
    let _r = summ.run;
    let _fs = summ.first_seq;
    let _ls = summ.last_seq;
    let _w = summ.workflow;
    let _sst = summ.steps_started;
    let _ssu = summ.steps_succeeded;
    let _asc = summ.actions_scheduled;
    let _are = summ.actions_resolved;
    let _sus = summ.suspensions;
    let _swr = summ.slots_written;
    let _ter = summ.terminal;
    let _ = step;
    let _ = RecoveryHydrationStub::Summary(summ);
    let _ = RecoveryHydrationStub::FrameSeed(
        RecoveryFrameSeedStub {
            summary: summ,
            first_step: StubStepIdx(0),
            step_count: 0,
            slot_count: 0,
            pc: 0,
        },
    );
    let _h = hyd.summary();
    let _supported: UnsupportedRecoveryStateStub = UnsupportedRecoveryStateStub::SUPPORTED;
    let _u = unsup_a.union(unsup_b);
    let _f = unsup_a.is_fully_supported();
    let _sv1 = unsup_a.slot_values;
    let _st1 = unsup_a.slot_taint;
    let _ap1 = unsup_a.action_payloads;
    let _pa1 = unsup_a.pending_actions;
}

pub use RecoveryFrameSeedStub as RecoveryFrameSeed;
pub use RecoveryHydrationStub as RecoveryHydration;
pub use RecoveryRuntimeSummaryStub as RecoveryRuntimeSummary;
pub use RecoveryTerminalStateStub as RecoveryTerminalState;
pub use RecoveredStepStateStub as RecoveredStepState;
pub use UnsupportedRecoveryStateStub as UnsupportedRecoveryState;
pub use StubEventSeq as EventSeq;
pub use StubRunId as RunId;
pub use StubSlotIdx as SlotIdx;
pub use StubStepIdx as StepIdx;
pub use StubWorkflowDigest as WorkflowDigest;

}
