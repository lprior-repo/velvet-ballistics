use vb_core::errors::EngineError;
use vb_core::frame::RunFrame;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;

use crate::primitives::for_each::{for_each_join, for_each_next, for_each_start};
use crate::test_harness::list_in_slot;

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(4, 8)?)
}

#[test]
fn for_each_start_returns_continue_when_list_has_items() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(42), SlotValue::I64(99)],
    )?;

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        body,
        done,
        Some(output_slot),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(42));
    Ok(())
}

#[test]
fn for_each_start_returns_done_when_list_is_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, input, vec![])?;

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        body,
        done,
        Some(output_slot),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn for_each_next_returns_continue_while_items_remain() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(7), SlotValue::I64(8)],
    )?;

    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(output_slot),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(output_slot)?, SlotValue::I64(7));
    Ok(())
}

#[test]
fn for_each_join_returns_done_signal() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let next_step = StepIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(42)],
    )?;

    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(next_step),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    Ok(())
}

#[test]
fn for_each_join_materializes_ordered_results() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;

    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let output_value = *run.read_slot(output_slot)?;
    let SlotValue::List(list_id) = output_value else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "output must be list",
        ));
    };
    let items = store.list(list_id)?;
    proptest::prop_assert_eq!(
        items,
        [SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)]
    );
    Ok(())
}

#[test]
fn for_each_start_returns_error_when_input_is_not_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    proptest::prop_assert_eq!(run.write_slot(input, SlotValue::I64(42)), Ok(()));
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "list");
            proptest::prop_assert_eq!(found, "number");
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_start_returns_error_when_limit_exceeded() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        2,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    match result {
        Err(EngineError::IterationLimitExceeded { resource }) => {
            proptest::prop_assert_eq!(resource, "for_each_limit")
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_start_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        None,
    );
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO)
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_next_returns_done_when_tail_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, iterator_slot, vec![])?;
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn for_each_next_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    list_in_slot(&mut run, &mut store, iterator_slot, vec![SlotValue::I64(1)])?;
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        None,
    );
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO)
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_next_returns_error_when_iterator_is_not_list() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    proptest::prop_assert_eq!(run.write_slot(iterator_slot, SlotValue::Bool(true)), Ok(()));
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "list");
            proptest::prop_assert_eq!(found, "boolean");
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_join_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let result = for_each_join(
        &mut run,
        SlotIdx::new(0),
        None,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO)
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_join_returns_error_when_next_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(1)],
    )?;
    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        None,
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::MissingNextStep { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO)
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_start_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)])?;
    let before = run.executed();
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn for_each_next_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, iterator_slot, vec![SlotValue::I64(1)])?;
    let before = run.executed();
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn for_each_start_limit_zero_allows_empty_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, input, vec![])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        0,
        StepIdx::new(1),
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn for_each_start_limit_zero_rejects_single_item() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        0,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    match result {
        Err(EngineError::IterationLimitExceeded { resource }) => {
            proptest::prop_assert_eq!(resource, "for_each_limit")
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_start_null_input_returns_type_mismatch() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    proptest::prop_assert_eq!(run.write_slot(input, SlotValue::Null), Ok(()));
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        SlotIdx::new(1),
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "list");
            proptest::prop_assert_eq!(found, "null");
        }
        other => proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue)),
    }
    Ok(())
}

#[test]
fn for_each_next_output_slot_same_as_iterator_overwrite() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    )?;
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        StepIdx::new(2),
        Some(iterator_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(iterator_slot)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 1);
        }
        other => proptest::prop_assert_eq!(other, SlotValue::I64(0)),
    }
    Ok(())
}

proptest::proptest! {
    #[test]
    fn iterator_tokens_and_empty_sentinel(source: u32, cursor: u32, malformed: i64) {
        let slot = SlotIdx::new(0);
        let source_token = SlotValue::I64(i64::from(source));
        let cursor_token = SlotValue::I64(i64::from(cursor));
        for (items, expected) in [
            (vec![], Ok(None)),
            (vec![source_token, cursor_token], Ok(Some((source, usize::try_from(cursor)?)))),
            (vec![source_token], Err(())),
            (vec![source_token, cursor_token, SlotValue::Null], Err(())),
            (vec![SlotValue::Null, cursor_token], Err(())),
            (vec![source_token, SlotValue::I64(malformed | i64::MIN)], Err(())),
            (vec![SlotValue::I64(i64::from(source) + (1i64 << 32)), cursor_token], Err(())),
        ] {
            let mut frame = fresh_frame()?;
            let mut store = ValueStore::new();
            list_in_slot(&mut frame, &mut store, slot, items)?;
            let actual = super::decode_for_each_advance_state(&frame, &store, slot)
                .map(|seed| seed.map(|s| (s.source_id.get(), s.cursor))).map_err(|_| ());
            proptest::prop_assert_eq!(actual, expected);
        }
    }
}
