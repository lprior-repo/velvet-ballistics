//! PS-009 proptest: Zero-duration / exact-deadline timer branch (POB-vb-fzgdn-040)
//! Production binding: crates/vb_runtime/src/shard/timer_wheel.rs TimerWheel::fire_expired
//!
//! Property: Timer at exact current deadline fires immediately; future timers preserved.

use proptest::prelude::*;
use vb_runtime::shard::PendingTimerKind;
use vb_runtime::shard::timer_wheel::TimerWheel;

proptest! {
    #[test]
    fn ps_009_exact_deadline_fires(
        n_runs in 1u16..10,
    ) {
        let mut wheel = TimerWheel::new();
        let deadline = std::time::Instant::now();

        for i in 0..n_runs {
            prop_assert_eq!(
                wheel.insert(
                    vb_core::ids::RunId::new(u64::from(i).saturating_add(1)),
                    deadline,
                    PendingTimerKind::Wait,
                ),
                Ok(())
            );
        }

        let fired = wheel.fire_expired(deadline);
        prop_assert_eq!(fired.len(), usize::from(n_runs));
        prop_assert!(wheel.is_empty());
    }

    #[test]
    fn ps_009_partial_fire_preserves_future(
        n_past in 0u16..5,
        n_future in 0u16..5,
    ) {
        let mut wheel = TimerWheel::new();
        let now = std::time::Instant::now();
        let past = now - std::time::Duration::from_millis(100);
        let future = now + std::time::Duration::from_secs(60);

        for i in 0..n_past {
            prop_assert_eq!(
                wheel.insert(
                    vb_core::ids::RunId::new(u64::from(i).saturating_add(1)),
                    past,
                    PendingTimerKind::Wait,
                ),
                Ok(())
            );
        }
        for i in 0..n_future {
            prop_assert_eq!(
                wheel.insert(
                    vb_core::ids::RunId::new(100u64.saturating_add(u64::from(i))),
                    future,
                    PendingTimerKind::Ask,
                ),
                Ok(())
            );
        }

        let fired = wheel.fire_expired(now);
        prop_assert_eq!(fired.len(), usize::from(n_past));
        prop_assert_eq!(wheel.len(), usize::from(n_future));
    }
}
