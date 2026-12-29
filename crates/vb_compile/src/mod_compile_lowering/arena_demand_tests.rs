use super::{Demand, OPEN_FOR_EACH_ITEMS, OPEN_REDUCE_ITEMS, loop_items};
use crate::{CompileError, compile_workflow};
use vb_core::{CompiledNodeKind as K, CompiledWorkflow, ResourceContract};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn source(max: &str, step: &str) -> String {
    format!(
        "version: velvet-ballistics/v1\nname: demand\nwhen: {{manual: {{}}}}\ninputs:\n  nums: {{is: list, of: number{max}}}\nsteps:\n{step}  - id: done\n    finish: {{result: '$input.nums'}}\n"
    )
}

fn for_each(id: &str, at_once: u32) -> String {
    format!(
        "  - id: {id}\n    for_each:\n      variable: {id}_item\n      input: '$input.nums'\n      at_once: {at_once}\n      steps:\n        - id: {id}_add\n          set: {{output: {id}_out, value: '${id}_item + 1'}}\n"
    )
}

fn plan(max: &str, step: &str) -> TestResult<(u16, Vec<u32>)> {
    let workflow = compile_workflow(source(max, step).as_bytes())?;
    Ok((workflow.resource_contract().max_slots, limits(&workflow)))
}

fn limits(workflow: &CompiledWorkflow) -> Vec<u32> {
    let parts = workflow.to_parts();
    let limits = parts.nodes.iter().filter_map(|node| match node.kind {
        K::ForEachStart { limit, .. } | K::ForEachConcurrentStart { limit, .. } => {
            Some(limit.get())
        }
        K::ReduceStart { limit, .. } => Some(limit),
        _ => None,
    });
    limits.collect()
}

fn is_refused(max: &str, step: &str) -> bool {
    let result = compile_workflow(source(max, step).as_bytes());
    matches!(result, Err(errors) if matches!(
        errors.0.as_slice(),
        [CompileError::InvalidInputSchema { field: "inputs.max", .. }]
    ))
}

#[test]
fn a_declared_maximum_gets_an_arena_that_the_loop_can_finish_in() -> TestResult {
    let default = ResourceContract::DEFAULT.max_slots;
    // The input, the empty results, the seed, the first cursor, then two for each item.
    check_assert_eq!(plan(", max: 500", &for_each("a", 1))?, (default, vec![500]));
    check_assert_eq!(plan(", max: 511", &for_each("a", 1))?, (1_026, vec![511]));
    check_assert_eq!(
        plan(", max: 1000", &for_each("a", 1))?,
        (2_004, vec![1_000])
    );
    check_assert_eq!(
        plan(", max: 1000", &for_each("a", 2))?,
        (default, vec![1_000])
    );
    Ok(())
}

#[test]
fn a_maximum_that_no_run_can_finish_is_refused() -> TestResult {
    for at_once in [1, 2] {
        check_condition!(plan(", max: 1400", &for_each("a", at_once)).is_ok());
        check_condition!(is_refused(", max: 1420", &for_each("a", at_once)));
        let two = for_each("a", at_once) + &for_each("b", at_once);
        check_condition!(plan(", max: 900", &two).is_ok());
        check_condition!(is_refused(", max: 1000", &two));
    }
    Ok(())
}

#[test]
fn a_list_without_a_maximum_gives_a_loop_a_bound_it_can_finish() -> TestResult {
    let reduce = "  - id: a\n    reduce:\n      variable: total\n      input: '$input.nums'\n      initial: '0'\n      steps:\n        - id: add\n          set: {output: next, value: '$total + 1'}\n";
    let default = ResourceContract::DEFAULT.max_slots;
    for open in ["", ", max: 65535"] {
        check_assert_eq!(
            plan(open, &for_each("a", 1))?,
            (default, vec![OPEN_FOR_EACH_ITEMS])
        );
        check_assert_eq!(plan(open, reduce)?, (default, vec![OPEN_REDUCE_ITEMS]));
        let two = for_each("a", 1) + &for_each("b", 1);
        check_assert_eq!(plan(open, &two)?.1, [OPEN_FOR_EACH_ITEMS; 2]);
    }
    check_assert_eq!((loop_items(65_534, 7), loop_items(65_535, 7)), (65_534, 7));
    Ok(())
}

#[test]
fn a_plan_without_a_loop_keeps_its_contract() -> TestResult {
    check_assert_eq!(
        plan(", max: 65535", "")?.0,
        ResourceContract::DEFAULT.max_slots
    );
    Ok(())
}

#[test]
fn result_lists_add_up_to_every_length() {
    for items in [0, 1, 2, 9] {
        let lists = (1..=items).map(Demand::list);
        assert_eq!(
            Demand::results(items),
            lists.fold(Demand::default(), Demand::plus)
        );
    }
}
