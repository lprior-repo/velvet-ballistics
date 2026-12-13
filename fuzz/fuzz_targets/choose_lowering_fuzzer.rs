#![no_main]
#![forbid(unsafe_code)]

use libfuzzer_sys::fuzz_target;
use vb_compile::{SlotCompiler, lower_choose};
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::workflow::SlotBranch;

fn fuzz_choose_lowering(
    branch_count: u8,
    conditions: &[u16],
    targets: &[u16],
    otherwise_val: Option<u16>,
) {
    let count = usize::from(branch_count.min(128));

    if conditions.is_empty() || targets.is_empty() {
        return;
    }

    let mut branches = Vec::new();
    if branches.try_reserve(count).is_err() {
        return;
    }
    for i in 0..count {
        let Some(cond_idx) = i.checked_rem(conditions.len()) else {
            return;
        };
        let Some(tgt_idx) = i.checked_rem(targets.len()) else {
            return;
        };
        let Some(condition) = conditions.get(cond_idx).copied() else {
            return;
        };
        let Some(target) = targets.get(tgt_idx).copied() else {
            return;
        };
        branches.push(SlotBranch {
            condition: SlotIdx::new(condition),
            target: StepIdx::new(target),
        });
    }

    let otherwise = otherwise_val.map(StepIdx::new);

    let mut builder = SlotCompiler::new();
    let _result = lower_choose(StepIdx::new(0), branches, otherwise, &mut builder);
}

fuzz_target!(|data: (u8, Vec<u16>, Vec<u16>, Option<u16>)| {
    let (branch_count, conditions, targets, otherwise_val) = data;
    fuzz_choose_lowering(branch_count, &conditions, &targets, otherwise_val);
});
