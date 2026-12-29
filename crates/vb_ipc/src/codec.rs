#![forbid(unsafe_code)]

use bytes::Bytes;

use crate::bounded::{BoundedPayload, MaxPayloadBytes};
use crate::error::IpcError;
use crate::payloads::IpcPayload;

pub fn encode_payload(
    payload: &IpcPayload,
    max_payload: MaxPayloadBytes,
) -> Result<BoundedPayload, IpcError> {
    let encoded_len =
        postcard::serialize_with_flavor(payload, postcard::ser_flavors::Size::default())
            .map_err(|_| IpcError::PayloadEncodeFailed)?;
    if encoded_len > max_payload.get() {
        return Err(IpcError::PayloadTooLarge {
            actual: encoded_len,
            limit: max_payload.get(),
        });
    }
    let bytes = postcard::to_allocvec(payload).map_err(|_| IpcError::PayloadEncodeFailed)?;
    BoundedPayload::new(Bytes::from(bytes), max_payload)
}

#[inline]
pub fn decode_payload(payload: &BoundedPayload) -> Result<IpcPayload, IpcError> {
    let (decoded, remainder) =
        postcard::take_from_bytes(payload.bytes()).map_err(|_| IpcError::PayloadDecodeFailed)?;
    if !remainder.is_empty() {
        return Err(IpcError::PayloadDecodeFailed);
    }
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::num::NonZeroUsize;
    use vb_core::RunId;

    #[test]
    fn decode_payload_rejects_trailing_bytes_after_unit_variant() -> Result<(), String> {
        let encoded = postcard::to_allocvec(&IpcPayload::Health);
        check_condition!(encoded.is_ok(), "encoding Health should succeed");
        let Ok(mut bytes) = encoded else {
            return Err("the test could not be set up".to_owned());
        };
        bytes.push(0x00);

        let bounded = BoundedPayload::new(Bytes::from(bytes), MaxPayloadBytes::DEFAULT);
        check_condition!(
            bounded.is_ok(),
            "payload with trailing byte should fit bound"
        );
        let Ok(bounded) = bounded else {
            return Err("the test could not be set up".to_owned());
        };

        check_assert_eq!(decode_payload(&bounded), Err(IpcError::PayloadDecodeFailed));
        Ok(())
    }

    #[test]
    fn decode_payload_rejects_trailing_bytes_after_struct_variant() -> Result<(), String> {
        let payload = IpcPayload::CancelRun {
            run_id: RunId::new(7),
        };
        let encoded = postcard::to_allocvec(&payload);
        check_condition!(encoded.is_ok(), "encoding CancelRun should succeed");
        let Ok(mut bytes) = encoded else {
            return Err("the test could not be set up".to_owned());
        };
        bytes.extend_from_slice(&[0xDE, 0xAD]);

        let bounded = BoundedPayload::new(Bytes::from(bytes), MaxPayloadBytes::DEFAULT);
        check_condition!(
            bounded.is_ok(),
            "payload with trailing bytes should fit bound"
        );
        let Ok(bounded) = bounded else {
            return Err("the test could not be set up".to_owned());
        };

        check_assert_eq!(decode_payload(&bounded), Err(IpcError::PayloadDecodeFailed));
        Ok(())
    }

    #[test]
    fn decode_payload_roundtrips_valid_payload() -> Result<(), String> {
        let payload = IpcPayload::InspectRun {
            run_id: RunId::new(42),
        };
        let encoded = encode_payload(&payload, MaxPayloadBytes::DEFAULT);
        check_condition!(encoded.is_ok(), "encoding InspectRun should succeed");
        let Ok(encoded) = encoded else {
            return Err("the test could not be set up".to_owned());
        };

        check_assert_eq!(decode_payload(&encoded), Ok(payload));
        Ok(())
    }

    #[test]
    fn encode_payload_rejects_oversized_payload_with_exact_bounds() -> Result<(), String> {
        let payload = IpcPayload::CancelRun {
            run_id: RunId::new(99),
        };
        let raw_len =
            postcard::serialize_with_flavor(&payload, postcard::ser_flavors::Size::default());
        check_condition!(raw_len.is_ok(), "measuring encoded size should succeed");
        let Ok(raw_len) = raw_len else {
            return Err("the test could not be set up".to_owned());
        };

        let tiny_limit = MaxPayloadBytes::new(NonZeroUsize::MIN);
        check_condition!(raw_len > tiny_limit.get());
        check_assert_eq!(
            encode_payload(&payload, tiny_limit),
            Err(IpcError::PayloadTooLarge {
                actual: raw_len,
                limit: tiny_limit.get(),
            })
        );
        Ok(())
    }

    #[test]
    fn encode_payload_accepts_payload_at_exact_bound() -> Result<(), String> {
        let payload = IpcPayload::CancelRun {
            run_id: RunId::new(99),
        };
        let raw_len =
            postcard::serialize_with_flavor(&payload, postcard::ser_flavors::Size::default());
        check_condition!(raw_len.is_ok(), "measuring encoded size should succeed");
        let Ok(raw_len) = raw_len else {
            return Err("the test could not be set up".to_owned());
        };
        let exact_limit = NonZeroUsize::new(raw_len);
        check_condition!(exact_limit.is_some(), "encoded length should be non-zero");
        let Some(exact_limit) = exact_limit else {
            return Err("the test could not be set up".to_owned());
        };

        let encoded = encode_payload(&payload, MaxPayloadBytes::new(exact_limit));
        check_condition!(encoded.is_ok(), "encoding at exact bound should succeed");
        let Ok(encoded) = encoded else {
            return Err("the test could not be set up".to_owned());
        };
        check_assert_eq!(encoded.bytes().len(), raw_len);
        check_assert_eq!(decode_payload(&encoded), Ok(payload));
        Ok(())
    }
}
