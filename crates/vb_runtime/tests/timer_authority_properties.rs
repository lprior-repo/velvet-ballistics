//! A pending timer answers only to its own generation, deadline and kind.
use proptest::prelude::*;
use std::time::{Duration, Instant};
use vb_core::ids::StepIdx;
use vb_runtime::shard::{PendingTimer, PendingTimerKind};

type Authority = (u64, u64, bool);

fn kind(wait: bool) -> PendingTimerKind {
    if wait {
        PendingTimerKind::Wait
    } else {
        PendingTimerKind::Ask
    }
}

/// Equal and unequal parts are both likely.
fn authority() -> impl Strategy<Value = Authority> {
    let generation = prop_oneof![0u64..4, (u64::MAX - 2)..=u64::MAX, any::<u64>()];
    (generation, 0u64..3, any::<bool>())
}

proptest! {
    #[test]
    fn a_timer_matches_exactly_its_own_authority(
        held in authority(),
        claimed in authority(),
        step in any::<u16>(),
    ) {
        let start = Instant::now();
        let deadline = |ticks: u64| start + Duration::from_nanos(ticks);
        let timer = PendingTimer {
            step: StepIdx::new(step),
            kind: kind(held.2),
            generation: held.0,
            deadline: deadline(held.1),
        };
        let matches = timer.matches_authority(claimed.0, deadline(claimed.1), kind(claimed.2));
        prop_assert_eq!(matches, held == claimed);
        prop_assert!(timer.matches_authority(held.0, deadline(held.1), kind(held.2)));
    }
}
