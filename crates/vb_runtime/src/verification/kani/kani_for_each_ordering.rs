#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::primitives::for_each::{for_each_join, for_each_next, for_each_start};
use vb_core::EngineSignal;
use vb_core::frame::RunFrame;
use vb_core::ids::{FanoutLimit, RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};
use vb_core::value_store::ValueStore;

const INPUT: SlotIdx = SlotIdx::new(0);
const ITEM: SlotIdx = SlotIdx::new(1);
const ITER: SlotIdx = SlotIdx::new(2);
const BODY: StepIdx = StepIdx::new(1);
const DONE: StepIdx = StepIdx::new(2);

fn frame() -> RunFrame {
    let Ok(run) = RunFrame::new(RunId::new(kani::any()), StepIdx::ZERO, 3, 3) else {
        panic!("three-step frame")
    };
    run
}

fn start(count: u8) -> (RunFrame, ValueStore) {
    let mut run = frame();
    let mut store = ValueStore::new();
    let mut items = Vec::with_capacity(usize::from(count));
    for index in 0..count {
        items.push(SlotValue::I64(i64::from(index)));
    }
    let Ok(source) = store.insert_list(items.into_boxed_slice()) else {
        panic!("bounded source list")
    };
    assert!(run.write_slot(INPUT, SlotValue::List(source)).is_ok());
    let result = for_each_start(
        &mut run,
        &mut store,
        INPUT,
        ITEM,
        FanoutLimit::new(256),
        BODY,
        DONE,
        Some(ITER),
    );
    assert!(matches!(result, Ok(EngineSignal::Continue)));
    (run, store)
}

// Original start domain includes 0..=16 elements, then the exit guard.
#[kani::proof]
#[kani::unwind(17)]
fn kani_for_each_ordering() {
    let count = kani::any::<u8>() % 17;
    let (run, _) = start(count);
    if count == 0 {
        assert_eq!(run.pc(), DONE);
    } else {
        assert_eq!(run.pc(), BODY);
        assert!(matches!(run.read_slot(ITEM), Ok(SlotValue::I64(0))));
    }
}

// At most eight items plus iterator states and the final done transition.
// The list arena stores one source and up to eight cursors before teardown.
#[kani::proof]
#[kani::unwind(10)]
fn kani_for_each_next_progression() {
    let count = kani::any::<u8>() % 8 + 1;
    let (mut run, mut store) = start(count);
    for index in 0..count {
        assert_eq!(run.pc(), BODY);
        assert!(
            matches!(run.read_slot(ITEM),Ok(SlotValue::I64(value)) if *value == i64::from(index))
        );
        assert!(matches!(
            for_each_next(&mut run, &mut store, ITER, BODY, DONE, Some(ITEM)),
            Ok(EngineSignal::Continue)
        ));
    }
    assert_eq!(run.pc(), DONE);
}

#[kani::proof]
// Three steps and slots, two list entries, and one loop exit.
#[kani::unwind(4)]
fn kani_for_each_join_passthrough() {
    let mut run = frame();
    let mut store = ValueStore::new();
    let Ok(id) = store.insert_list([SlotValue::I64(kani::any()), SlotValue::I64(kani::any())])
    else {
        panic!("bounded result list")
    };
    let value = SlotValue::List(id);
    assert!(
        run.write_slot_with_taint(INPUT, value, Taint::Secret)
            .is_ok()
    );
    assert!(matches!(
        for_each_join(&mut run, INPUT, Some(ITEM), Some(DONE), BODY),
        Ok(EngineSignal::Continue)
    ));
    assert_eq!(run.pc(), DONE);
    assert!(matches!(run.read_slot(ITEM),Ok(actual) if *actual == value));
    assert!(matches!(run.read_taint(ITEM), Ok(Taint::Secret)));
}
