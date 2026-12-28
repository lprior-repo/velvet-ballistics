#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::primitives::together::{join_with_result, together_branch, together_start};
use std::mem::ManuallyDrop;
use vb_core::EngineSignal;
use vb_core::frame::RunFrame;
use vb_core::ids::{BranchCount, BranchIdx, RunId, SlotIdx, StepIdx};
use vb_core::value::SlotValue;
use vb_core::value_store::ValueStore;

// All proofs use ten steps, up to eight branches, and two slots. The
// eleven-iteration bound includes the exit guard for the longest loop.
fn frame() -> RunFrame {
    let Ok(mut run) = RunFrame::new(RunId::new(kani::any()), StepIdx::ZERO, 10, 2) else {
        panic!("ten-step frame")
    };
    run.set_max_parallel_in_flight(u16::MAX);
    run
}

#[kani::proof]
#[kani::unwind(11)]
fn kani_together_ordering() {
    let mut run = frame();
    let mut store = ValueStore::new();
    // The ten-step fixture has eight branch entries between start and join.
    let branches = [
        StepIdx::new(1),
        StepIdx::new(2),
        StepIdx::new(3),
        StepIdx::new(4),
        StepIdx::new(5),
        StepIdx::new(6),
        StepIdx::new(7),
        StepIdx::new(8),
    ];
    let count = kani::any::<u8>() % 9;
    let Some(slice) = branches.get(..usize::from(count)) else {
        panic!("bounded branch count")
    };
    let result = together_start(
        &mut run,
        &mut store,
        slice,
        StepIdx::new(9),
        Some(SlotIdx::new(0)),
    );
    if count == 0 {
        assert!(result.is_err());
        assert_eq!(run.pc(), StepIdx::ZERO);
    } else {
        assert!(matches!(result, Ok(EngineSignal::Continue)));
        assert_eq!(run.pc(), StepIdx::new(1));
    }
    assert_eq!(run.parallel_in_flight(), u16::from(count));
}

#[kani::proof]
#[kani::unwind(11)]
fn kani_together_branch_first_branch() {
    let mut run = frame();
    let entry = StepIdx::new(kani::any::<u16>() % 8 + 1);
    let result = together_branch(
        &mut run,
        &mut ValueStore::new(),
        BranchIdx::new(0),
        entry,
        StepIdx::new(9),
        SlotIdx::new(0),
        Some(SlotIdx::new(1)),
    );
    assert!(matches!(result, Ok(EngineSignal::Continue)));
    assert_eq!(run.pc(), entry);
}

// Together these two proofs cover every pair of u16 counters. The join
// control path consumes a list handle, not the contents of the list arena.
// The underflow label needs 28 bytes plus the memcmp exit guard.
#[kani::proof]
#[kani::unwind(29)]
fn kani_together_join_pif_reduction() {
    let count: u16 = kani::any();
    let in_flight: u16 = kani::any();
    if count <= in_flight {
        check_join(count, in_flight);
    }
}

// memcmp checks 28 bytes of "parallel_in_flight underflow" plus its exit guard.
#[kani::proof]
#[kani::unwind(29)]
fn kani_together_join_underflow_preserves_state() {
    let count: u16 = kani::any();
    let in_flight: u16 = kani::any();
    if count > in_flight {
        check_join(count, in_flight);
    }
}

fn check_join(count: u16, in_flight: u16) {
    let mut run = frame();
    assert!(ManuallyDrop::new(run.add_parallel_in_flight(in_flight)).is_ok());
    let list = vb_core::ListId::new(kani::any());
    let joined = SlotValue::List(vb_core::ListId::new(kani::any()));
    let acc = SlotIdx::new(0);
    let out = SlotIdx::new(1);
    assert!(ManuallyDrop::new(run.write_slot(acc, SlotValue::List(list))).is_ok());
    assert!(ManuallyDrop::new(run.write_slot(out, SlotValue::I64(99))).is_ok());
    let next = StepIdx::new(9);
    let mut collected = false;
    let result = ManuallyDrop::new(join_with_result(
        &mut run,
        BranchCount::new(count),
        Some(out),
        Some(next),
        StepIdx::new(8),
        |frame, slot| {
            assert_eq!(slot, out);
            assert_eq!(frame.parallel_in_flight(), in_flight);
            assert!(matches!(frame.read_slot(acc), Ok(SlotValue::List(id)) if *id == list));
            collected = true;
            Ok((joined, vb_core::Taint::Clean))
        },
    ));
    if count > in_flight {
        assert!(!collected);
        assert!(matches!(run.read_slot(out), Ok(SlotValue::I64(99))));
        assert!(result.is_err());
        assert_eq!(run.parallel_in_flight(), in_flight);
        assert_eq!(run.pc(), StepIdx::ZERO);
    } else {
        assert!(collected);
        assert!(matches!(run.read_slot(out), Ok(value) if *value == joined));
        assert!(matches!(&*result, Ok(EngineSignal::Continue)));
        assert_eq!(run.pc(), next);
        assert_eq!(run.parallel_in_flight(), in_flight - count);
    }
}
