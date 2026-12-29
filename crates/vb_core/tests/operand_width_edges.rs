#![forbid(unsafe_code)]

#[path = "../src/engine/expr_eval/operand_bounds.rs"]
mod operand_bounds;

#[test]
fn current_length_can_fit_without_room_for_another_operand() {
    use operand_bounds::{empty, fits, room, top};
    for (len, cap, fits_now, can_push, last) in [
        (0, 0, true, false, None),
        (1, 0, false, false, Some(0)),
        (254, 255, true, true, Some(253)),
        (255, 255, true, false, Some(254)),
    ] {
        assert_eq!(fits(usize::from(len), usize::from(cap)), fits_now);
        assert_eq!(room(len, cap), can_push);
        assert_eq!(empty(usize::from(len)), last.is_none());
        assert_eq!(top(len), last);
    }
}

#[test]
fn operand_key_identity_requires_all_32_bits() {
    use operand_bounds::same_key;
    assert!(same_key(u32::MAX, u32::MAX));
    // Distinguish truncation to a byte, a halfword, or just dropping bit 31.
    for bit in [0x100, 0x1_0000, 0x8000_0000] {
        assert!(!same_key(0, bit));
        assert!(!same_key(bit, 0));
    }
}
