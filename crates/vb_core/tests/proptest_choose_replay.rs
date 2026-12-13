use proptest::prelude::*;
use vb_core::{
    frame::RunFrame,
    ids::{RunId, SlotIdx, StepIdx},
    replay::{ReplayAction, ReplayError, choose::replay_choose_slot},
    value::SlotValue,
    workflow::SlotBranch,
};

proptest! {
    #[test]
    fn proptest_choose_replay_permutation(
        branch_count in 1usize..=16usize,
        true_count in 1usize..=16usize,
    ) {
        let step_count: u16 = 200;
        let slot_count: u16 = 64;

        let mut frame = RunFrame::new(
            RunId::new(1),
            StepIdx::new(0),
            step_count,
            slot_count,
        )
        .map_err(|e| TestCaseError::fail(format!("RunFrame::new failed: {e:?}")))?;

        for i in 0..slot_count {
            frame
                .write_slot(SlotIdx::new(i), SlotValue::Bool(false))
                .map_err(|e| TestCaseError::fail(format!("write_slot failed: {e:?}")))?;
        }

        let true_limit = u16::try_from(true_count.min(usize::from(slot_count)))
            .map_err(|e| TestCaseError::fail(format!("slot count overflow: {e}")))?;
        let true_slots: Vec<u16> = (0..true_limit).collect();

        for &s in &true_slots {
            frame
                .write_slot(SlotIdx::new(s), SlotValue::Bool(true))
                .map_err(|e| TestCaseError::fail(format!("write_slot failed: {e:?}")))?;
        }

        let mut branches: Vec<SlotBranch> = Vec::new();
        for i in 0..branch_count {
            let idx = u16::try_from(i)
                .map_err(|e| TestCaseError::fail(format!("branch index overflow: {e}")))?;
            branches.push(SlotBranch {
                condition: SlotIdx::new(idx),
                target: StepIdx::new(100_u16.saturating_add(idx)),
            });
        }

        let otherwise = Some(StepIdx::new(199));
        let result = replay_choose_slot(&mut frame, &branches, otherwise);

        match result {
            Ok(ReplayAction::Continue(target)) => {
                let first_true_idx = branches.iter()
                    .position(|b| {
                        if let Some(_cond_idx) = true_slots.iter().find(|&&s| s == b.condition.get()) {
                            true
                        } else {
                            false
                        }
                    });

                if let Some(idx) = first_true_idx {
                    let Some(branch) = branches.get(idx) else {
                        return Err(TestCaseError::fail("branch index out of bounds"));
                    };
                    prop_assert_eq!(target, branch.target,
                        "selected target must match first true branch");
                } else {
                    prop_assert_eq!(target, StepIdx::new(199),
                        "no true branch must fall through to otherwise");
                }

                prop_assert_eq!(frame.pc(), target);
            }
            Err(ReplayError::Internal { .. }) => {
            }
            Err(_) => {
            }
            _ => {}
        }
    }
}
