#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::primitives::wait_ask::ask;
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::SlotValue;

// The old shard, store and action-failure replicas never called the runtime.
// Exercise the actual suspension boundary with a prompt and optional timeout.
// A single step has two slots and no capabilities. The longest frame
// initialization or teardown loop visits both slots plus its exit guard.
#[kani::proof]
#[kani::unwind(3)]
fn vt2f_shard_lower_semantics() {
    let Ok(mut frame) = RunFrame::new(RunId::new(kani::any()), StepIdx::ZERO, 1, 2) else {
        panic!("single-step frame");
    };
    let prompt = match kani::any::<u8>() {
        0 => SlotValue::Bool(kani::any()),
        1 => SlotValue::I64(kani::any()),
        _ => SlotValue::Null,
    };
    let timeout = if kani::any() {
        SlotValue::I64(kani::any())
    } else {
        SlotValue::Bool(kani::any())
    };
    let prompt_slot = SlotIdx::new(0);
    let timeout_slot = SlotIdx::new(1);
    assert!(frame.write_slot(prompt_slot, prompt).is_ok());
    assert!(frame.write_slot(timeout_slot, timeout).is_ok());
    let has_timeout: bool = kani::any();
    let before = frame.executed();
    let result = ask(&mut frame, prompt_slot, has_timeout.then_some(timeout_slot));
    if matches!(prompt, SlotValue::Bool(_))
        || (has_timeout && matches!(timeout, SlotValue::Bool(_)))
    {
        assert!(matches!(
            result,
            Err(vb_core::EngineError::TypeMismatch { .. })
        ));
        assert_eq!(frame.executed(), before);
    } else {
        assert!(matches!(result, Ok(vb_core::EngineSignal::AwaitingAsk)));
        assert_eq!(frame.executed(), before + 1);
    }
}
