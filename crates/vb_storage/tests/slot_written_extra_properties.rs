#![forbid(unsafe_code)]

//! SlotWritten envelope round trips and decode error classification.

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::Taint;
use vb_storage::slot_extra::{
    DecodedSlotWrittenExtra, SLOT_WRITTEN_EXTRA_PREFIX, SlotWrittenExtraError,
    decode_slot_written_extra, encode_slot_written_extra,
};

fn taint_strategy() -> impl Strategy<Value = Taint> {
    prop_oneof![
        Just(Taint::Clean),
        Just(Taint::DerivedFromSecret),
        Just(Taint::Secret),
        Just(Taint::Random),
        Just(Taint::TimeDependent),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn slot_written_extra_round_trips(
        taint in taint_strategy(),
        frame_extra in proptest::option::of(proptest::collection::vec(any::<u8>(), 0..256)),
    ) {
        let encoded = encode_slot_written_extra(taint, frame_extra.clone())
            .map_err(|err| TestCaseError::fail(format!("encode failed: {err:?}")))?;
        match decode_slot_written_extra(&encoded) {
            Ok(DecodedSlotWrittenExtra::Envelope(envelope)) => {
                prop_assert_eq!(envelope.taint, taint);
                prop_assert_eq!(envelope.frame_extra, frame_extra);
            }
            other => {
                return Err(TestCaseError::fail(format!(
                    "encoded envelope decoded as {other:?}"
                )));
            }
        }
    }

    #[test]
    fn arbitrary_bytes_decode_to_value_or_decode_failed(
        bytes in proptest::collection::vec(any::<u8>(), 0..512),
    ) {
        // Random bytes almost always take the legacy path. Exercise the envelope parser too.
        let mut envelope = SLOT_WRITTEN_EXTRA_PREFIX.to_vec();
        envelope.extend_from_slice(&bytes);
        for input in [&bytes, &envelope] {
            if let Err(err) = decode_slot_written_extra(input) {
                prop_assert_eq!(err, SlotWrittenExtraError::DecodeFailed);
            }
        }
    }
}
