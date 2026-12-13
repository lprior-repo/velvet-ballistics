#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_core::ids::FanoutLimit;
use vb_core::workflow::CompiledNodeKind;

use super::super::SlotCompiler;
use super::super::part_02::bounded_collect::lower_bounded_collect as lower_canonical_collect;
use super::{ScopeMaps, collect_input_strategy, safe_step_idx, scoped_input};

proptest! {
    #[test]
    fn emits_four_nodes_with_consecutive_offsets(
        id in safe_step_idx(),
        input in collect_input_strategy(),
    ) {
        let mut builder = SlotCompiler::new();
        let current_id = id;
        let maps = ScopeMaps::default();

        let result = lower_canonical_collect(
            0,
            current_id,
            scoped_input(&input, None, &maps),
            &mut builder,
        );

        if result.is_ok() {
            let nodes = builder.nodes;

            prop_assert_eq!(nodes.len(), 4,
                "lower_canonical_collect must emit exactly 4 nodes for a single-step body");

            prop_assert_eq!(nodes[0].id.get(), current_id.get(),
                "node[0] must be at id");
            prop_assert!(
                matches!(&nodes[0].kind, CompiledNodeKind::CollectStart { .. }),
                "node[0] must be CollectStart"
            );

            prop_assert_eq!(nodes[1].id.get(), current_id.get().saturating_add(1),
                "node[1] must be at id+1");

            prop_assert_eq!(nodes[2].id.get(), current_id.get().saturating_add(2),
                "node[2] must be at id+2");
            prop_assert!(
                matches!(&nodes[2].kind, CompiledNodeKind::CollectNext { .. }),
                "node[2] must be CollectNext"
            );

            prop_assert_eq!(nodes[3].id.get(), current_id.get().saturating_add(3),
                "node[3] must be at id+3");
            prop_assert!(
                matches!(&nodes[3].kind, CompiledNodeKind::CollectFinish { .. }),
                "node[3] must be CollectFinish"
            );
        }
    }

    #[test]
    fn advance_and_finish_share_collector_slot(
        id in safe_step_idx(),
        input in collect_input_strategy(),
    ) {
        let mut builder = SlotCompiler::new();
        let maps = ScopeMaps::default();
        let result = lower_canonical_collect(
            0,
            id,
            scoped_input(&input, None, &maps),
            &mut builder,
        );

        if result.is_ok() {
            let nodes = &builder.nodes;

            prop_assert!(
                matches!(&nodes[0].kind, CompiledNodeKind::CollectStart { .. }),
                "node[0] must be CollectStart"
            );

            if let (
                CompiledNodeKind::CollectNext { collector_slot: next_collector, .. },
                CompiledNodeKind::CollectFinish { collector_slot: finish_collector },
            ) = (&nodes[2].kind, &nodes[3].kind) {
                prop_assert_eq!(*next_collector, *finish_collector,
                    "CollectNext.collector_slot must match CollectFinish.collector_slot");
            } else {
                prop_assert!(false,
                    "nodes 2/3 must be CollectNext/CollectFinish");
            }
        }
    }

    #[test]
    fn collect_start_limit_and_page_size_correct(
        id in safe_step_idx(),
        input in collect_input_strategy(),
    ) {
        let mut builder = SlotCompiler::new();
        let maps = ScopeMaps::default();
        let result = lower_canonical_collect(
            0,
            id,
            scoped_input(&input, None, &maps),
            &mut builder,
        );

        if result.is_ok() {
            match &builder.nodes[0].kind {
                CompiledNodeKind::CollectStart { limit, page_size, .. } => {
                    match input.pages.unwrap_or(1).checked_mul(input.items.unwrap_or(1)) {
                        Some(expected) => {
                            prop_assert_eq!(*limit, FanoutLimit::new(expected),
                                "CollectStart.limit must equal pages.unwrap_or(1) * items.unwrap_or(1)");
                            prop_assert_eq!(*page_size, input.items.unwrap_or(1),
                                "CollectStart.page_size must equal items.unwrap_or(1)");
                        }
                        None => prop_assert!(false,
                            "ok result implies pages * items fits u32"),
                    }
                }
                _ => prop_assert!(false, "node[0] must be CollectStart"),
            }
        }
    }
}
