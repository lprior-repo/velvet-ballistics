//! A 1 KiB application limit and the protocol default are distinct contracts.
use bytes::Bytes;
use std::num::NonZeroUsize;
use vb_ipc::{BoundedPayload, IpcError, MaxPayloadBytes};

pub fn check_limits(data: &[u8]) -> Result<BoundedPayload, IpcError> {
    let small_limit = MaxPayloadBytes::new(NonZeroUsize::new(1024).unwrap_or(NonZeroUsize::MIN));
    assert_eq!(small_limit.get(), 1024);
    let bytes = Bytes::copy_from_slice(data);
    let small = checked(bytes.clone(), small_limit);
    if let Ok(payload) = small {
        assert!(payload.bytes().len() <= 1024);
    }
    checked(bytes, MaxPayloadBytes::DEFAULT)
}

fn checked(bytes: Bytes, max: MaxPayloadBytes) -> Result<BoundedPayload, IpcError> {
    let actual = bytes.len();
    let limit = max.get();
    let result = BoundedPayload::new(bytes.clone(), max);
    if actual > limit {
        assert_eq!(result, Err(IpcError::PayloadTooLarge { actual, limit }));
    } else {
        assert_eq!(result.as_ref().map(BoundedPayload::bytes), Ok(&bytes));
    }
    result
}
