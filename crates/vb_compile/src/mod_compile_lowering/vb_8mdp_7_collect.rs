#![cfg(test)]
#![forbid(unsafe_code)]

use crate::{StepAst, StepPrimitive};
use proptest::prelude::*;
use std::collections::HashMap;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_expr::expr_typecheck::ExprType;

use super::part_02::{CanonicalScope, bounded_collect::CollectLowering};

fn single_set_body() -> impl Strategy<Value = Vec<StepAst>> {
    any::<i64>().prop_map(|value| {
        vec![StepAst {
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
        }]
    })
}

#[derive(Debug, Clone)]
struct CollectInput {
    source: String,
    pages: Option<u32>,
    items: Option<u32>,
    body: Vec<StepAst>,
}

fn collect_input_strategy() -> impl Strategy<Value = CollectInput> {
    (
        "[0-9]".prop_map(|s: String| s),
        any::<Option<u32>>(),
        any::<Option<u32>>(),
        single_set_body(),
    )
        .prop_map(|(source, pages, items, body)| CollectInput {
            source,
            pages,
            items,
            body,
        })
}

fn safe_step_idx() -> impl Strategy<Value = StepIdx> {
    (0u16..=65530u16).prop_map(StepIdx::new)
}

#[derive(Default)]
struct ScopeMaps {
    outputs: HashMap<String, SlotIdx>,
    step_outputs: HashMap<String, SlotIdx>,
    slot_types: HashMap<SlotIdx, ExprType>,
}

fn scoped_collect<'a>(
    source: &'a str,
    pages: Option<u32>,
    items: Option<u32>,
    body: &'a [StepAst],
    next: Option<StepIdx>,
    maps: &'a ScopeMaps,
) -> CollectLowering<'a> {
    CollectLowering {
        source,
        variable: "batch",
        pages,
        items,
        body,
        next,
        scope: CanonicalScope {
            outputs: &maps.outputs,
            step_outputs: &maps.step_outputs,
            slot_types: &maps.slot_types,
            parent: None,
        },
    }
}

fn scoped_input<'a>(
    input: &'a CollectInput,
    next: Option<StepIdx>,
    maps: &'a ScopeMaps,
) -> CollectLowering<'a> {
    scoped_collect(
        &input.source,
        input.pages,
        input.items,
        &input.body,
        next,
        maps,
    )
}

#[path = "vb_8mdp_7_collect_proptests.rs"]
mod proptests;

#[path = "vb_8mdp_7_collect_tests.rs"]
mod unit_tests;
