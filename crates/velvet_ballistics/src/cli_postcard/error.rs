#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PostcardError {
    InvalidMagic,
    InvalidHeaderLength,
    PayloadTooLarge,
    VersionTooOld,
    VersionTooNew,
    WrongKind,
    DigestMismatch,
    CrcMismatch,
    PayloadMetadataMismatch,
    JsonPayloadDecodeFailed,
    DecodeFailed,
}

impl std::fmt::Display for PostcardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidMagic => write!(f, "invalid magic bytes in postcard header"),
            Self::InvalidHeaderLength => write!(f, "invalid header length in postcard"),
            Self::PayloadTooLarge => write!(
                f,
                "encoded postcard payload exceeds the {} byte limit (64 KiB); use --emit yaml for larger output",
                super::MAX_PAYLOAD
            ),
            Self::VersionTooOld => write!(f, "postcard schema version is too old"),
            Self::VersionTooNew => write!(f, "postcard schema version is too new"),
            Self::WrongKind => write!(f, "postcard kind is not supported"),
            Self::DigestMismatch => write!(f, "payload digest mismatch"),
            Self::CrcMismatch => write!(f, "header CRC mismatch"),
            Self::PayloadMetadataMismatch => write!(f, "postcard payload metadata mismatch"),
            Self::JsonPayloadDecodeFailed => write!(f, "postcard JSON payload decode failed"),
            Self::DecodeFailed => write!(f, "postcard decode failed: data too short"),
        }
    }
}

impl std::error::Error for PostcardError {}
