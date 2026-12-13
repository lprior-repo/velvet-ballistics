#![cfg(kani)]
#![forbid(unsafe_code)]


use vb_core::engine::EngineSignal;
use vb_core::errors::EngineError;
use vb_core::frame::RunFrame;
use vb_core::ids::{FanoutLimit, RunId, SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;

use crate::primitives::for_each::{for_each_join, for_each_next, for_each_start};

fn make_test_frame(slots: u16) -> Result<RunFrame, EngineError> {
    RunFrame::new(RunId::new(0), StepIdx::new(0), 10, slots)
}

fn insert_test_list(store: &mut ValueStore, items: &[SlotValue]) -> Result<SlotValue, EngineError> {
    let list_id = store
        .insert_list(items.to_vec().into_boxed_slice())
        .map_err(|_| EngineError::InternalInvariantViolation {
            reason: "list insert failed".into(),
        })?;
    Ok(SlotValue::List(list_id))
}


#[kani::proof]
#[kani::unwind(30)]
fn kani_for_each_ordering() {
    let item_count: u8 = kani::any();
    kani::assume(item_count <= 16);

    let mut store = ValueStore::new();
    let mut run = match make_test_frame(5) {
        Ok(r) => r,
        Err(_) => return,
    };

    let mut items: Vec<SlotValue> = Vec::with_capacity(item_count as usize);
    for i in 0..item_count {
        items.push(SlotValue::I64(i as i64));
    }
    let input_value = match insert_test_list(&mut store, &items) {
        Ok(v) => v,
        Err(_) => return,
    };

    let input_slot = SlotIdx::new(0);
    run.write_slot(input_slot, input_value)
        .expect("write input slot");

    let item_slot = SlotIdx::new(1);
    let body_step = StepIdx::new(1);
    let done_step = StepIdx::new(2);

    match for_each_start(
        &mut run,
        &mut store,
        input_slot,
        item_slot,
        FanoutLimit::new(256),
        body_step,
        done_step,
        Some(SlotIdx::new(4)),
    ) {
        Ok(signal) => match signal {
            EngineSignal::Continue => {
                if item_count == 0 {
                    assert_eq!(run.pc(), done_step, "empty list must jump to done");
                } else {
                    assert_eq!(run.pc(), body_step, "non-empty list must jump to body");

                    let bound = run.read_slot(item_slot).expect("read item_slot");
                    assert_eq!(*bound, SlotValue::I64(0), "first item must be I64(0)");
                }
            }
            _ => {
            }
        },
        Err(_e) => {
        }
    }

    kani::cover!(item_count == 0);
    kani::cover!(item_count == 1);
    kani::cover!(item_count > 1);
}

#[kani::proof]
#[kani::unwind(30)]
fn kani_for_each_next_progression() {
    let item_count: u8 = kani::any();
    kani::assume(item_count >= 2);
    kani::assume(item_count <= 8);

    let mut store = ValueStore::new();
    let mut run = match make_test_frame(5) {
        Ok(r) => r,
        Err(_) => return,
    };

    let mut items: Vec<SlotValue> = Vec::with_capacity(item_count as usize);
    for i in 0..item_count {
        items.push(SlotValue::I64(i as i64));
    }
    let input_value = match insert_test_list(&mut store, &items) {
        Ok(v) => v,
        Err(_) => return,
    };

    let input_slot = SlotIdx::new(0);
    run.write_slot(input_slot, input_value)
        .expect("write input slot");

    let item_slot = SlotIdx::new(1);
    let body_step = StepIdx::new(1);
    let done_step = StepIdx::new(2);
    let iterator_slot = SlotIdx::new(4);

    let _ = for_each_start(
        &mut run,
        &mut store,
        input_slot,
        item_slot,
        FanoutLimit::new(256),
        body_step,
        done_step,
        Some(iterator_slot),
    );

    let mut expected_item: i64 = 1;
    let mut remaining = (item_count - 1) as usize;

    for _ in 0..(item_count as usize).min(7) {
        if remaining == 0 {
            break;
        }
        match for_each_next(
            &mut run,
            &mut store,
            iterator_slot,
            body_step,
            done_step,
            Some(item_slot),
        ) {
            Ok(signal) => match signal {
                EngineSignal::Continue => {
                    if remaining > 0 {
                        let bound = run.read_slot(item_slot).expect("read item_slot");
                        assert_eq!(
                            *bound,
                            SlotValue::I64(expected_item),
                            "for_each_next must bind item {} in order",
                            expected_item
                        );
                        expected_item += 1;
                        remaining -= 1;
                    }
                }
                _ => {
                    break;
                }
            },
            Err(_) => {
                break;
            }
        }
    }
}

#[kani::proof]
fn kani_for_each_join_passthrough() {
    let mut store = ValueStore::new();
    let mut run = match make_test_frame(5) {
        Ok(r) => r,
        Err(_) => return,
    };

    let result_list = vec![SlotValue::I64(42), SlotValue::I64(7)];
    let output_value = insert_test_list(&mut store, &result_list).expect("insert result");
    let materialized_slot = SlotIdx::new(3);
    run.write_slot(materialized_slot, output_value)
        .expect("write materialized");

    let output_slot = SlotIdx::new(4);
    let next_step = StepIdx::new(9);

    match for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(next_step),
        StepIdx::new(8),
    ) {
        Ok(signal) => match signal {
            EngineSignal::Continue => {
                assert_eq!(run.pc(), next_step, "join must continue to next step");
                let output = run.read_slot(output_slot).expect("read output");
                assert_eq!(
                    *output, output_value,
                    "join must pass through the materialized list"
                );
            }
            _ => {
            }
        },
        Err(_) => {}
    }

    kani::cover!(true, "join_passthrough_path");
    kani::cover!(
        run.read_slot(output_slot).is_ok(),
        "join_output_slot_readable"
    );
}
