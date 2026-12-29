#![forbid(unsafe_code)]

use vb_core::RunId;
use vb_storage::recovery::{RecoveryError, hydrate_run_frame_from_events};

#[test]
fn empty_events_refuse_the_requested_run_before_seed_replay() {
    for raw in [0, 1, 1 << 63, u64::MAX] {
        let run = RunId::new(raw);
        assert_eq!(
            hydrate_run_frame_from_events(&[], run).err(),
            Some(RecoveryError::NoRecoveryData { run })
        );
    }
}
