#![forbid(unsafe_code)]

use crate::recovery::hydrate_support::decode_postcard_exact;
use vb_core::SlotValue;

// Postcard encodes SlotValue::Bool as tag 1 and a single boolean byte.
#[kani::proof]
#[kani::unwind(5)]
fn recovery_exact_bool_slot() {
    let byte: u8 = kani::any();
    assert!(decode_postcard_exact::<SlotValue>(&[]).is_err());
    assert!(decode_postcard_exact::<SlotValue>(&[1]).is_err());
    let result = decode_postcard_exact::<SlotValue>(&[1, byte]);
    if byte <= 1 {
        assert!(matches!(result, Ok(SlotValue::Bool(value)) if value == (byte == 1)));
    } else {
        assert!(result.is_err());
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn recovery_exact_slot_suffix() {
    let byte: u8 = kani::any();
    let suffix: u8 = kani::any();
    let result = decode_postcard_exact::<SlotValue>(&[1, byte, suffix]);
    if byte <= 1 {
        assert!(matches!(
            result,
            Err(postcard::Error::DeserializeBadEncoding)
        ));
    } else {
        assert!(result.is_err());
    }
}
