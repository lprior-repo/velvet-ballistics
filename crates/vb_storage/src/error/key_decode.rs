#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum KeyDecodeError {
    #[error("storage key is empty")]
    EmptyKey,
    #[error("unknown storage key prefix: {prefix:#04x}")]
    UnknownPrefix { prefix: u8 },
    #[error(
        "storage key length mismatch for prefix {prefix:#04x}: expected {expected}, got {actual}"
    )]
    KeyLengthMismatch {
        prefix: u8,
        expected: usize,
        actual: usize,
    },
    #[error("invalid run identifier (zero) in storage key")]
    InvalidRunId,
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
