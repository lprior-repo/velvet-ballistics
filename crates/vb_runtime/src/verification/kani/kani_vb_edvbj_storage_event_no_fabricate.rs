#![cfg(kani)]
#![forbid(unsafe_code)]

// Check event identity and the default journal dispatch boundary. The private
// Fjall adapter conversion is exercised by every_variant_maps_without_fabrication
// in journal/tests/proptest_vb_edvbj_all_24_variants.rs.
use crate::RuntimeError;
use crate::journal::{NoopRuntimeJournal, RuntimeJournal, RuntimeJournalEvent};
use vb_core::ids::{ActionId, RunId, StepIdx};
use vb_storage::EventSeq;

fn boundary(run: RunId) -> RuntimeJournalEvent {
    RuntimeJournalEvent::AskScheduled {
        run,
        step: StepIdx::new(kani::any()),
    }
}

#[kani::proof]
fn kani_run_layer_no_fabricate() {
    let run = RunId::new(kani::any());
    let event = RuntimeJournalEvent::RunFailed {
        run,
        attempt: kani::any(),
    };
    assert_eq!(event.run_id(), run);
}

#[kani::proof]
fn kani_action_layer_no_fabricate() {
    let run = RunId::new(kani::any());
    let event = RuntimeJournalEvent::ActionCompleted {
        run,
        step: StepIdx::new(kani::any()),
        action: ActionId::new(kani::any()),
    };
    assert_eq!(event.run_id(), run);
}

#[kani::proof]
fn kani_boundary_layer_no_fabricate() {
    let run = RunId::new(kani::any());
    assert_eq!(boundary(run).run_id(), run);
}

#[kani::proof]
// memcmp checks the 24 bytes of storage_event_conversion and exits.
#[kani::unwind(25)]
fn kani_dispatch_no_fabricate() {
    let event = boundary(RunId::new(kani::any()));
    let seq = EventSeq::new(kani::any());
    assert!(matches!(
        // Retain the result without running recursive storage error destructors.
        &*std::mem::ManuallyDrop::new(NoopRuntimeJournal.convert_to_storage_event(event, seq)),
        Err(RuntimeError::UnsupportedOperation {
            operation: "storage_event_conversion"
        })
    ));
}

#[kani::proof]
fn kani_layer_consistency() {
    let run = RunId::new(kani::any());
    let event = RuntimeJournalEvent::WaitScheduled {
        run,
        step: StepIdx::new(kani::any()),
    };
    assert_eq!(event.run_id(), boundary(run).run_id());
    assert_ne!(event.kind(), boundary(run).kind());
}

#[kani::proof]
fn kani_event_kind_enumeration() {
    let run = RunId::new(kani::any());
    let step = StepIdx::new(kani::any());
    let event = RuntimeJournalEvent::WaitResolved { run, step };
    assert_eq!(event.kind(), "WaitResolved");
    assert_eq!(boundary(run).kind(), "AskScheduled");
    assert_eq!(
        RuntimeJournalEvent::RunFailed {
            run,
            attempt: kani::any()
        }
        .kind(),
        "RunFailed"
    );
}
