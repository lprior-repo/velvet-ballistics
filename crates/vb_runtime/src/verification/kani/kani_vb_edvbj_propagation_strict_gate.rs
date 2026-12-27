#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::journal::{RuntimeJournal, RuntimeJournalEvent};
use crate::{RuntimeError, RuntimeResult};
use vb_core::ids::RunId;
use vb_storage::EventSeq;

// Supply the append port only. The default sequenced method is under proof.
struct Port {
    run: RunId,
    fail: bool,
}

impl RuntimeJournal for Port {
    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        assert_eq!(event.run_id(), self.run);
        if self.fail {
            Err(RuntimeError::JournalPoisoned)
        } else {
            Ok(())
        }
    }

    fn probe(&self) -> RuntimeResult<()> {
        Ok(())
    }
}

#[kani::proof]
fn kani_append_sequenced_propagation() {
    let run = RunId::new(kani::any());
    let port = Port {
        run,
        fail: kani::any(),
    };
    let event = RuntimeJournalEvent::RunFailed {
        run,
        attempt: kani::any(),
    };
    // Retain the result without running recursive storage error destructors.
    let result =
        std::mem::ManuallyDrop::new(port.append_sequenced(event, EventSeq::new(kani::any())));
    if port.fail {
        assert!(matches!(&*result, Err(RuntimeError::JournalPoisoned)));
    } else {
        assert!(result.is_ok());
    }
}
