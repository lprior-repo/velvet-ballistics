#![forbid(unsafe_code)]

use super::KeyPrefix;
use crate::error::KeyDecodeError;
use std::ops::Range;

fn key_length_mismatch(prefix: KeyPrefix, actual: usize) -> KeyDecodeError {
    KeyDecodeError::KeyLengthMismatch {
        prefix: prefix.to_u8(),
        expected: prefix.expected_key_len(),
        actual,
    }
}

pub(super) fn key_array<const N: usize>(
    bytes: &[u8],
    prefix: KeyPrefix,
    range: Range<usize>,
) -> Result<[u8; N], KeyDecodeError> {
    let slice = bytes
        .get(range)
        .ok_or_else(|| key_length_mismatch(prefix, bytes.len()))?;
    <[u8; N]>::try_from(slice).map_err(|_| key_length_mismatch(prefix, bytes.len()))
}

pub(super) fn key_byte(
    bytes: &[u8],
    prefix: KeyPrefix,
    index: usize,
) -> Result<u8, KeyDecodeError> {
    bytes
        .get(index)
        .copied()
        .ok_or_else(|| key_length_mismatch(prefix, bytes.len()))
}
