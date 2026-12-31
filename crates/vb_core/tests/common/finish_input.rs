use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

/// Supply the result read by the single-step Finish fixture.
pub(super) fn slots() -> Box<[CompiledInputSlot]> {
    Box::new([CompiledInputSlot {
        slot: vb_core::SlotIdx::ZERO,
        kind: InputSlotKind::Any,
        constraint: CompiledInputConstraint::required(),
    }])
}
