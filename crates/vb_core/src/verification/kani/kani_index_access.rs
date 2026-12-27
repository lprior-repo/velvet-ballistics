#![forbid(unsafe_code)]

#[path = "value_store_handles.rs"]
mod value_store_handles;
use crate::ids::{SlotIdx, StepIdx};
use crate::value::SlotValue;

#[kani::proof]
// One initial state plus loop exit. Cells come from a symbolic slice;
// a bounds error contains only the rejected index.
#[kani::unwind(2)]
fn kani_write_slot_in_bounds() {
    let mut frame = crate::frame::arbitrary_slot_frame();
    let slot = SlotIdx::new(kani::any());
    if slot.get() < frame.slot_count() {
        assert!(frame.write_slot(slot, SlotValue::Null).is_ok());
        assert!(matches!(frame.read_slot(slot), Ok(SlotValue::Null)));
    }
}

#[kani::proof]
// One initial state plus loop exit. Cells come from a symbolic slice;
// a bounds error contains only the rejected index.
#[kani::unwind(2)]
fn kani_read_slot_in_bounds() {
    let mut frame = crate::frame::arbitrary_slot_frame();
    let slot = SlotIdx::new(kani::any());
    if slot.get() < frame.slot_count() {
        assert!(frame.write_slot(slot, SlotValue::I64(42)).is_ok());
        assert!(matches!(frame.read_slot(slot), Ok(SlotValue::I64(42))));
    }
}

#[kani::proof]
// One initial state plus loop exit. Cells come from a symbolic slice;
// a bounds error contains only the rejected index.
#[kani::unwind(2)]
fn kani_write_slot_out_of_bounds() {
    let mut frame = crate::frame::arbitrary_slot_frame();
    let slot = SlotIdx::new(kani::any());
    if slot.get() >= frame.slot_count() {
        assert!(matches!(frame.write_slot(slot, SlotValue::Null),
            Err(crate::CoreError::SlotOutOfBounds { slot: actual }) if actual == slot));
    }
}

#[kani::proof]
// One initial state plus loop exit. Cells come from a symbolic slice;
// a bounds error contains only the rejected index.
#[kani::unwind(2)]
fn kani_read_slot_out_of_bounds() {
    let frame = crate::frame::arbitrary_slot_frame();
    let slot = SlotIdx::new(kani::any());
    if slot.get() >= frame.slot_count() {
        assert!(matches!(frame.read_slot(slot),
            Err(crate::CoreError::SlotOutOfBounds { slot: actual }) if actual == slot));
    }
}

#[kani::proof]
// Up to sixteen distinct writes and reads, plus each loop exit.
#[kani::unwind(17)]
fn kani_multiple_slots_sequential() {
    let mut frame = crate::frame::arbitrary_slot_frame();
    let slot_count = frame.slot_count().min(16);
    for i in 0..slot_count {
        let slot = SlotIdx::new(i);
        let value = SlotValue::I64(i as i64);
        let write_result = frame.write_slot(slot, value);
        kani::assert(write_result.is_ok(), "write_slot succeeds for slot");
    }

    for i in 0..slot_count {
        let slot = SlotIdx::new(i);
        let read_result = frame.read_slot(slot);
        assert!(matches!(read_result, Ok(SlotValue::I64(actual)) if *actual == i64::from(i)));
    }
}

#[kani::proof]
fn kani_step_idx_valid() {
    let raw: u16 = kani::any();
    let idx = StepIdx::new(raw);
    kani::assert(idx.get() == raw, "StepIdx::new preserves value");
}

#[kani::proof]
fn kani_slot_idx_valid() {
    let raw: u16 = kani::any();
    let idx = SlotIdx::new(raw);
    kani::assert(idx.get() == raw, "SlotIdx::new preserves value");
}
