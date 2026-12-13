#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ArtifactInvalidSource {
    #[error("payload digest mismatch")]
    PayloadDigestMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ArtifactEnvelopeError {
    #[error("bad record magic: {found:#010x}")]
    BadMagic { found: u32 },
    #[error("unsupported record schema version: {version}")]
    UnsupportedSchemaVersion { version: u16 },
    #[error("record schema migration required from {from} to {to}")]
    MigrationRequired { from: u16, to: u16 },
    #[error("record kind {kind} does not belong to magic {magic:#010x}")]
    RecordKindFamilyMismatch { magic: u32, kind: u16 },
    #[error("record header length mismatch: {found}")]
    HeaderLengthMismatch { found: u32 },
    #[error("record payload too large: {len} > {max}")]
    PayloadTooLarge { len: u32, max: u32 },
    #[error("record header checksum mismatch")]
    HeaderChecksumMismatch,
    #[error("record payload digest mismatch")]
    PayloadDigestMismatch,
    #[error("unexpected end of record")]
    UnexpectedEof,
    #[error("postcard payload decode failed")]
    PostcardDecodeFailed,
    #[error("invalid gate count: {found}")]
    InvalidGateCount { found: u8 },
    #[error("missing required proof flag: {flag:?}")]
    MissingRequiredProofFlag { flag: crate::admission::ProofFlag },
}
