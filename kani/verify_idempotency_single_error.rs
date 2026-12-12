
#![forbid(unsafe_code)]

use vb_core::action::{verify_idempotency, ActionContract, Idempotency, RetrySafety, SideEffect};
use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};

#[kani::proof]
#[kani::unwind(8)]
fn verify_idempotency_single_error() {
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

    let frame = RunFrame::new(RunId::new(1), StepIdx::new(0), 4, 4);
    kani::assume(frame.is_ok());
    let mut frame = frame.ok().unwrap();

    {
        let r = frame.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(10), Taint::Clean);
        kani::assume(r.is_ok());
    }
    {
        let r = frame.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(20), Taint::Secret);
        kani::assume(r.is_ok());
    }
    {
        let r = frame.write_slot_with_taint(SlotIdx::new(2), SlotValue::I64(30), Taint::Secret);
        kani::assume(r.is_ok());
    }
    {
        let r = frame.write_slot_with_taint(SlotIdx::new(3), SlotValue::I64(40), Taint::Clean);
        kani::assume(r.is_ok());
    }

    let key_slots = [
        SlotIdx::new(0),
        SlotIdx::new(1),
        SlotIdx::new(2),
        SlotIdx::new(3),
    ];

    let result = verify_idempotency(&contract, &key_slots, &frame);

    kani::assert(result.is_err(), "verify_idempotency must return Err when any key slot is tainted");

    if let Err(err) = &result {
        let is_missing = matches!(err, vb_core::action::IdempotencyViolation::MissingKey(_));
        let is_secret = matches!(err, vb_core::action::IdempotencyViolation::SecretInKey(_));
        let is_random = matches!(err, vb_core::action::IdempotencyViolation::RandomInKey(_));
        let is_time = matches!(err, vb_core::action::IdempotencyViolation::TimeInKey(_));

        let variant_count = [is_missing, is_secret, is_random, is_time]
            .iter()
            .filter(|&&b| b)
            .count();

        kani::assert(variant_count == 1, "Error result must contain exactly one error variant (short-circuit)");
    }
}
