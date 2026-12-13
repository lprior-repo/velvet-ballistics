#![no_main]

use libfuzzer_sys::fuzz_target;
use vb_storage::slot_extra::{
    DecodedSlotWrittenExtra, SLOT_WRITTEN_EXTRA_PREFIX, SlotWrittenExtraError,
    decode_slot_written_extra, encode_slot_written_extra,
};

fuzz_target!(|data: &[u8]| {
    let (mode, payload) = match data.split_first() {
        Some((&mode, payload)) => (mode % 6, Some(payload)),
        None => (0, None),
    };
    let input = match mode {
        0 => match encode_slot_written_extra(vb_core::Taint::Clean, payload.map(<[u8]>::to_vec)) {
            Ok(envelope) => envelope,
            Err(_) => return,
        },
        1 => {
            let mut envelope = SLOT_WRITTEN_EXTRA_PREFIX.to_vec();
            if let Some(first) = envelope.first_mut() {
                *first ^= 0x01;
            }
            envelope.extend(data.iter().take(32).copied());
            envelope
        }
        2 => SLOT_WRITTEN_EXTRA_PREFIX.to_vec(),
        3 => payload.map_or_else(Vec::new, <[u8]>::to_vec),
        4 => {
            let mut envelope = SLOT_WRITTEN_EXTRA_PREFIX.to_vec();
            envelope.extend(data.iter().take(16).copied());
            envelope
        }
        _ => match encode_slot_written_extra(vb_core::Taint::Clean, payload.map(<[u8]>::to_vec)) {
            Ok(mut envelope) => {
                if let Some(bytes) = envelope.get_mut(SLOT_WRITTEN_EXTRA_PREFIX.len()..) {
                    let middle = bytes.len().wrapping_div(2);
                    if let Some(byte) = bytes.get_mut(middle) {
                        *byte ^= 0xFF;
                    }
                }
                envelope
            }
            Err(_) => return,
        },
    };

    let result = decode_slot_written_extra(&input);

    match result {
        Ok(DecodedSlotWrittenExtra::Envelope(env)) => {
            let encoded = encode_slot_written_extra(env.taint, env.frame_extra);
            assert!(
                encoded.is_ok(),
                "Re-encode of decoded envelope must succeed"
            );
        }
        Ok(DecodedSlotWrittenExtra::LegacyFrameExtra(_)) => {}
        Err(err) => assert_eq!(err, SlotWrittenExtraError::DecodeFailed, "Unexpected error"),
    }
});
