#[kani::proof]
// Frame construction and teardown visit at most 16 cells plus the loop exit.
#[kani::unwind(17)]
fn read_slot_no_panic() {
    // These accessors use only cells[slot]. Padding a shorter frame to 16
    // preserves every valid index and the initial state of its selected cell.
    let slot_count = 16;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, slot_count);
    let Ok(mut frame) = frame else {
        unreachable!("valid frame dimensions")
    };

    let init_result = frame.write_slot(slot, SlotValue::Null);
    assert!(init_result.is_ok());

    let result = frame.read_slot(slot);
    kani::assert(
        matches!(result, Ok(SlotValue::Null)),
        "read_slot with valid idx returns Ok",
    );
}

#[kani::proof]
// Frame construction and teardown visit at most 16 cells plus the loop exit.
#[kani::unwind(17)]
fn write_slot_no_panic() {
    // These accessors use only cells[slot]. Padding a shorter frame to 16
    // preserves every valid index and the initial state of its selected cell.
    let slot_count = 16;
    let slot = SlotIdx::new(kani::any::<u16>() % slot_count);

    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, 1, slot_count);
    let Ok(mut frame) = frame else {
        unreachable!("valid frame dimensions")
    };

    let result = frame.write_slot(slot, SlotValue::Null);
    kani::assert(result.is_ok(), "write_slot with valid idx returns Ok");
    assert!(matches!(frame.read_slot(slot), Ok(SlotValue::Null)));
}
