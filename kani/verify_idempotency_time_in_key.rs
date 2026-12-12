
#![forbid(unsafe_code)]

use vb_core::action::{verify_idempotency, ActionContract, Idempotency, RetrySafety, SideEffect};
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};

#[kani::proof]
#[kani::unwind(6)]
fn verify_idempotency_time_in_key() {
    let contract = ActionContract {
        id: vb_core::ids::ActionId::new(0),
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 1000,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        idempotency: Idempotency::IdempotentExternal,
        required_capabilities: Box::new([]),
    };

    let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2);
    kani::assume(frame.is_ok());
    let mut frame = frame.ok().unwrap();

    let r = frame.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(42), Taint::TimeDependent);
    kani::assume(r.is_ok());

    let key_slots = [SlotIdx::new(0)];

    let result = verify_idempotency(&contract, &key_slots, &frame);

    kani::assert(result.is_err() && matches!(result, Err(vb_core::action::IdempotencyViolation::TimeInKey(0))), "TimeInKey enforced — Taint::TimeDependent rejected in idempotency key");
}
