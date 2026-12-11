#![forbid(unsafe_code)]
//! Key decode error types for storage key parsing.
//!
//! Separate from `JournalError` because key decoding is a pure parsing
//! operation that does not involve I/O or persistence.

/// Errors produced by `decode_storage_key` and `try_key_prefix`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum KeyDecodeError {
    /// Input is empty (length 0).
    #[error("storage key is empty")]
    EmptyKey,
    /// First byte is not one of the nine known prefix constants.
    #[error("unknown storage key prefix: {prefix:#04x}")]
    UnknownPrefix {
        /// The unknown prefix byte encountered.
        prefix: u8,
    },
    /// Input length does not match the expected key size for the given prefix.
    #[error(
        "storage key length mismatch for prefix {prefix:#04x}: expected {expected}, got {actual}"
    )]
    KeyLengthMismatch {
        /// The prefix byte (one of the nine known prefixes).
        prefix: u8,
        /// The expected key length in bytes.
        expected: usize,
        /// The actual input length in bytes.
        actual: usize,
    },
    /// RunId field decoded as 0 (invalid per domain rules).
    #[error("invalid run identifier (zero) in storage key")]
    InvalidRunId,
    /// EventSeq field decoded as u64::MAX (reserved sentinel).
    #[error("reserved event sequence sentinel (u64::MAX) in storage key")]
    ReservedSeqSentinel,
}

#[cfg(test)]
mod tests {
    use super::KeyDecodeError;
    use std::error::Error as _;

    #[test]
    fn key_decode_error_display_and_error_trait() {
        let cases = [
            (KeyDecodeError::EmptyKey, "empty"),
            (KeyDecodeError::UnknownPrefix { prefix: 0xAA }, "0xaa"),
            (
                KeyDecodeError::KeyLengthMismatch {
                    prefix: 0x04,
                    expected: 17,
                    actual: 8,
                },
                "expected 17, got 8",
            ),
            (KeyDecodeError::InvalidRunId, "invalid run identifier"),
            (KeyDecodeError::ReservedSeqSentinel, "u64::MAX"),
        ];
        for (err, expected_substr) in cases {
            let rendered = err.to_string();
            assert!(
                rendered.contains(expected_substr),
                "expected `{rendered}` to contain `{expected_substr}`"
            );
            assert!(err.source().is_none());
        }
    }
}
