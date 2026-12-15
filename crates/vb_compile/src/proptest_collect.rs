#![cfg(test)]
#![forbid(unsafe_code)]

use super::SlotCompiler;
use super::part_02::{
    CanonicalScope,
    bounded_collect::{CollectLowering, lower_bounded_collect as lower_canonical_collect},
};
use super::part_04::emit_single_body_set;
use crate::{StepAst, StepPrimitive};
use proptest::prelude::*;
use std::collections::HashMap;
use vb_core::ids::{SlotIdx, StepIdx};

fn single_set_body_strategy() -> impl Strategy<Value = Vec<StepAst>> {
    prop_oneof![any::<i64>().prop_map(|value| vec![StepAst {
        id: "set_step".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "x".to_string(),
            value: value.to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }]),]
}

#[derive(Debug, Clone)]
struct CollectInput {
    pub source: String,
    pub pages: Option<u32>,
    pub items: Option<u32>,
    pub body: Vec<StepAst>,
}

fn collect_input_strategy() -> impl Strategy<Value = CollectInput> {
    (
        "\\d+".prop_map(|s: String| s),
        any::<Option<u32>>(),
        any::<Option<u32>>(),
        single_set_body_strategy(),
    )
        .prop_map(|(source, pages, items, body)| CollectInput {
            source,
            pages,
            items,
            body,
        })
}

proptest! {
    #[test]
    fn proptest_collect(body in single_set_body_strategy()) {
        let id = StepIdx::new(0);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_ok(), "valid Set body should succeed");

        prop_assert_eq!(builder.nodes.len(), 1, "exactly 1 node for single-Set body");
    }

    #[test]
    fn proptest_collect_empty(_unit in Just(())) {
        let empty_body: Vec<StepAst> = vec![];
        let id = StepIdx::new(0);
        let slot = SlotIdx::new(1);
        let mut builder = SlotCompiler::new();

        let result = emit_single_body_set(&empty_body, id, id.as_usize(), slot, None, &mut builder, false);

        prop_assert!(result.is_err(), "empty body should return error");

        prop_assert_eq!(builder.nodes.len(), 0, "no nodes for empty body");
    }

    #[test]
    fn proptest_collect_traversal(input in collect_input_strategy()) {
        let id = StepIdx::new(0);
        let mut builder = SlotCompiler::new();

        let outputs = HashMap::new();
        let step_outputs = HashMap::new();
        let slot_types = HashMap::new();
        let collect = CollectLowering {
            source: &input.source,
            variable: "batch",
            pages: input.pages,
            items: input.items,
            body: &input.body,
            next: None,
            scope: CanonicalScope {
                outputs: &outputs,
                step_outputs: &step_outputs,
                slot_types: &slot_types,
                parent: None,
            },
        };
        let result = lower_canonical_collect(0, id, collect, &mut builder);

        if result.is_ok() {
            prop_assert_eq!(builder.nodes.len(), 4, "exactly 4 nodes for valid collect");
        }
    }
}

proptest! {
    #[test]
    fn proptest_collect_ir_structure(input in collect_input_strategy()) {
        let id: u16 = 100;
        prop_assume!(id <= 65532);

        let mut builder = SlotCompiler::new();

        let outputs = HashMap::new();
        let step_outputs = HashMap::new();
        let slot_types = HashMap::new();
        let collect = CollectLowering {
            source: &input.source,
            variable: "batch",
            pages: input.pages,
            items: input.items,
            body: &input.body,
            next: None,
            scope: CanonicalScope {
                outputs: &outputs,
                step_outputs: &step_outputs,
                slot_types: &slot_types,
                parent: None,
            },
        };
        let result = lower_canonical_collect(0, StepIdx::new(id), collect, &mut builder);

        if result.is_ok() {
            let nodes = builder.nodes.as_slice();
            let [start, body, advance, finish] = nodes else {
                return Err(proptest::test_runner::TestCaseError::fail("expected exactly four lowered nodes"));
            };
            prop_assert_eq!(nodes.len(), 4, "exactly 4 nodes emitted");

            prop_assert_eq!(start.id.get(), id, "node 0 id = id");
            prop_assert_eq!(body.id.get(), id + 1, "node 1 id = id+1");
            prop_assert_eq!(advance.id.get(), id + 2, "node 2 id = id+2");
            prop_assert_eq!(finish.id.get(), id + 3, "node 3 id = id+3");

            prop_assert!(
                matches!(&start.kind, vb_core::CompiledNodeKind::CollectStart { .. }),
                "node 0 is CollectStart"
            );
            prop_assert!(
                matches!(&body.kind, vb_core::CompiledNodeKind::SetConst { .. }),
                "node 1 is SetConst"
            );
            prop_assert!(
                matches!(&advance.kind, vb_core::CompiledNodeKind::CollectNext { .. }),
                "node 2 is CollectNext"
            );
            prop_assert!(
                matches!(&finish.kind, vb_core::CompiledNodeKind::CollectFinish { .. }),
                "node 3 is CollectFinish"
            );
        }
    }
}
