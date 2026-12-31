//! A 1 KiB application limit and the protocol default are distinct contracts.
use bytes::Bytes;
use std::num::NonZeroUsize;
use vb_ipc::{BoundedPayload, IpcError, MaxPayloadBytes};

pub fn check_limits(data: &[u8]) -> Result<BoundedPayload, IpcError> {
    let bytes = Bytes::copy_from_slice(data);
    let small_limit = MaxPayloadBytes::new(NonZeroUsize::new(1024).unwrap_or(NonZeroUsize::MIN));
    let small = BoundedPayload::new(bytes.clone(), small_limit);
    assert_bounds(&bytes, small_limit, 1024, &small);

    let default = MaxPayloadBytes::DEFAULT;
    let result = BoundedPayload::new(bytes.clone(), default);
    assert_bounds(&bytes, default, default.get(), &result);
    result
}

fn assert_bounds(
    bytes: &Bytes,
    max: MaxPayloadBytes,
    limit: usize,
    result: &Result<BoundedPayload, IpcError>,
) {
    assert_eq!(max.get(), limit);
    let actual = bytes.len();
    if actual > limit {
        assert_eq!(result, &Err(IpcError::PayloadTooLarge { actual, limit }));
    } else {
        assert_eq!(result.as_ref().map(BoundedPayload::bytes), Ok(bytes));
    }
}
