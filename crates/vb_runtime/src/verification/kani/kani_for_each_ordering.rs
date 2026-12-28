#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::primitives::body_entry::LegacyEntry;
use crate::primitives::for_each::{ForEachStartRequest, for_each_join, start as first};
use crate::primitives::iteration::{self, Cursor, Plan};
use std::mem::ManuallyDrop;
use vb_core::EngineSignal;
use vb_core::ListId;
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

// These are the same indexed source items as the arena fixture. Observe
// each requested cursor directly at the production allocation boundary.
const ITEMS: [SlotValue; 16] = [
    SlotValue::I64(0),
    SlotValue::I64(1),
    SlotValue::I64(2),
    SlotValue::I64(3),
    SlotValue::I64(4),
    SlotValue::I64(5),
    SlotValue::I64(6),
    SlotValue::I64(7),
    SlotValue::I64(8),
    SlotValue::I64(9),
    SlotValue::I64(10),
    SlotValue::I64(11),
    SlotValue::I64(12),
    SlotValue::I64(13),
    SlotValue::I64(14),
    SlotValue::I64(15),
];

fn source(count: u8) -> &'static [SlotValue] {
    let Some(items) = ITEMS.get(..usize::from(count)) else {
        panic!("bounded source list")
    };
    items
}

fn published_start(count: u8) -> ManuallyDrop<RunFrame> {
    let mut run = frame();
    let list = ListId::new(kani::any());
    assert!(ManuallyDrop::new(run.write_slot(INPUT, SlotValue::List(list))).is_ok());
    let request = ForEachStartRequest {
        input: INPUT,
        item_slot: ITEM,
        limit: FanoutLimit::new(256),
        body: BODY,
        done: DONE,
        output: Some(ITER),
    };
    let first = first::first_item(list, ITER, Taint::Clean, source(count));
    let state = ListId::new(kani::any());
    let result = first::publish(&mut run, first, request, state, Taint::Clean);
    assert!(matches!(
        &*ManuallyDrop::new(result),
        Ok(EngineSignal::Continue)
    ));
    assert!(
        matches!(&*ManuallyDrop::new(run.read_slot(ITER)), Ok(SlotValue::List(id)) if *id == state)
    );
    ManuallyDrop::new(run)
}

// Original start domain includes 0..=16 elements, then the exit guard.
#[kani::proof]
#[kani::unwind(17)]
fn kani_for_each_ordering() {
    let count = kani::any::<u8>() % 17;
    let run = published_start(count);
    if count == 0 {
        assert_eq!(run.pc(), DONE);
    } else {
        assert_eq!(run.pc(), BODY);
        assert!(matches!(
            &*ManuallyDrop::new(run.read_slot(ITEM)),
            Ok(SlotValue::I64(0))
        ));
    }
}

// At most eight items plus iterator states and the final done transition.
// Quantify over the publication position. Every cursor is still advanced in
// order. Each body reentry overwrites both slots and preserves Pending, so
// earlier writes cannot affect the selected publication. The counter cannot
// reach overflow in eight steps.
#[kani::proof]
#[kani::unwind(10)]
fn kani_for_each_next_progression() {
    let count = kani::any::<u8>() % 8 + 1;
    let mut run = published_start(count);
    let Ok(SlotValue::List(list)) = run.read_slot(INPUT) else {
        panic!("expected source list")
    };
    let mut cursor = Cursor {
        slot: ITER,
        source: *list,
        index: 1,
        taint: Taint::Clean,
        overflow: "for_each cursor overflow",
    };
    let items = source(count);
    assert_eq!(run.pc(), BODY);
    assert!(matches!(run.read_slot(ITEM), Ok(SlotValue::I64(0))));
    let position = kani::any::<u8>() % count + 1;
    for index in 1..position {
        assert!(
            matches!(cursor.visit(items,DONE),iteration::Visit::Item(SlotValue::I64(value)) if value == i64::from(index))
        );
        let Some(next) = cursor.next_index() else {
            panic!("bounded cursor")
        };
        cursor.index = next;
    }
    assert_eq!(cursor.index, usize::from(position));
    let result = match cursor.visit(items, DONE) {
        iteration::Visit::Item(item) => {
            let Some(next) = cursor.next_index() else {
                panic!("bounded next position")
            };
            assert_eq!(next, usize::from(position) + 1);
            iteration::publish::<LegacyEntry>(
                &mut run,
                cursor,
                ITEM,
                BODY,
                item,
                Taint::Clean,
                ListId::new(kani::any()),
            )
        }
        iteration::Visit::Done(done) => {
            iteration::commit::<LegacyEntry>(&mut run, Plan::Done(done), |_, _| {
                panic!("done allocated a state")
            })
        }
    };
    assert!(matches!(
        &*ManuallyDrop::new(result),
        Ok(EngineSignal::Continue)
    ));
    if position == count {
        assert_eq!(run.pc(), DONE);
    } else {
        assert_eq!(run.pc(), BODY);
        assert!(
            matches!(run.read_slot(ITEM),Ok(SlotValue::I64(value)) if *value==i64::from(position))
        );
    }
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
