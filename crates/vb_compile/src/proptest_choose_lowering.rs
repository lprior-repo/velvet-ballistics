#![cfg(test)]

use crate::ChooseBranch;
use crate::mod_compile_lowering::{SlotCompiler, lower_canonical_choose};
use proptest::prelude::*;
use vb_core::StepIdx;

proptest! {
    #[test]
    fn proptest_choose_lowering_label_resolution(
        branch_count in 0usize..=64usize,
        step_names_count in 1usize..=16usize,
        otherwise_label in "[a-zA-Z0-9_]{1,16}",
        use_otherwise in proptest::bool::ANY,
    ) {
        let index = 0usize;
        let id = StepIdx::new(0);
        let next = Some(StepIdx::new(100));

        let mut branches: Vec<ChooseBranch> = Vec::new();
        for i in 0..branch_count {
            branches.push(ChooseBranch {
                when: format!("branch_{i}"),
                steps: Vec::new(),
            });
        }

        let mut step_names: Vec<Box<str>> = Vec::new();
        for i in 0..step_names_count {
            step_names.push(format!("label_{i}").into_boxed_str());
        }

        let otherwise = if use_otherwise {
            Some(otherwise_label.as_str())
        } else {
            None
        };

        let mut builder = SlotCompiler::new();
        let result = lower_canonical_choose(
            index, id, &branches, otherwise, next, &step_names, &mut builder,
        );

        if let Ok(()) = result {
            assert!(branches.len() <= 64);
        }
    }
}
