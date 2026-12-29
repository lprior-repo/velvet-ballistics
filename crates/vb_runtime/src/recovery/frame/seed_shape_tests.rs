use super::*;
use crate::recovery::tests::shape_validation_seed;
use vb_core::{ActionId, SlotIdx, SlotValue, StepIdx, Taint};

#[test]
fn each_seed_domain_requires_distinct_keys_within_its_own_extent() {
    let mut seed = shape_validation_seed();
    seed.step_count = 3;
    seed.first_step = StepIdx::new(2);
    seed.pc = StepIdx::new(1);
    let invalid = Err(RuntimeError::InvalidRecoveryHydration);
    for left in 0..=3 {
        for right in 0..=3 {
            let steps = [left, right].map(|i| RecoveredStepEntry {
                step: StepIdx::new(i),
                state: RecoveredStepState::Running,
            });
            let slots = [left, right].map(|i| RecoveredSlotEntry {
                slot: SlotIdx::new(i),
                value: SlotValue::I64(1),
                taint: Taint::Clean,
            });
            let pending = [left, right].map(|i| RecoveredPendingAction {
                step: StepIdx::new(i),
                action: ActionId::new(1),
            });
            let expected = |n| {
                if left != right && left.max(right) < n {
                    Ok(())
                } else {
                    invalid.clone()
                }
            };
            assert_eq!(validate_recovered_step_entries(&steps, 3), expected(3));
            assert_eq!(validate_recovered_slot_entries(&slots, 2), expected(2));
            assert_eq!(validate_pending_action_entries(&pending, 3), expected(3));
        }
    }
    seed.steps = [2, 0, 1]
        .map(|i| RecoveredStepEntry {
            step: StepIdx::new(i),
            state: RecoveredStepState::Running,
        })
        .into();
    seed.slots.clear();
    seed.slot_count = 0;
    assert_eq!(validate_recovery_seed_shape(&seed), Ok(()));
    assert_eq!(validate_seed_entry_caps(&seed, 2, 0), invalid);
    seed.steps = [2, 0, 2]
        .map(|i| RecoveredStepEntry {
            step: StepIdx::new(i),
            state: RecoveredStepState::Running,
        })
        .into();
    assert_eq!(validate_recovery_seed_shape(&seed), invalid);
}

#[test]
fn dimensions_and_caps_reject_each_excess_independently() {
    let mut seed = shape_validation_seed();
    let invalid = Err(RuntimeError::InvalidRecoveryHydration);
    assert_eq!(validate_seed_dimensions(&seed, 0), invalid);
    for (first, pc) in [(0, 2), (2, 0), (u16::MAX, 1)] {
        seed.first_step = StepIdx::new(first);
        seed.pc = StepIdx::new(pc);
        assert_eq!(validate_seed_dimensions(&seed, 2), invalid);
    }
    seed.first_step = StepIdx::new(1);
    seed.pc = StepIdx::ZERO;
    assert_eq!(validate_seed_dimensions(&seed, 2), Ok(()));
    seed.pending_actions = [0, 1]
        .map(|i| RecoveredPendingAction {
            step: StepIdx::new(i),
            action: ActionId::new(1),
        })
        .into();
    assert_eq!(validate_seed_entry_caps(&seed, 2, 1), Ok(()));
    assert_eq!(validate_seed_entry_caps(&seed, 1, 2), invalid);
    assert_eq!(validate_seed_entry_caps(&seed, 2, 0), invalid);
    seed.pending_actions.clear();
    assert_eq!(validate_seed_entry_caps(&seed, 0, 1), invalid);
}
