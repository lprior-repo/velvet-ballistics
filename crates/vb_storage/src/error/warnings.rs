use vb_core::DiagnosticCode;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum VerificationWarning {
    #[error(
        "record schema version {found} is older than current {current} — migration may be required"
    )]
    SchemaVersionMismatch { found: u16, current: u16 },
}

pub const VERIFICATION_WARNING_SCHEMA_MISMATCH_CODE: DiagnosticCode = DiagnosticCode::new(0x5001);

impl VerificationWarning {
    #[must_use]
    pub const fn diagnostic_code(&self) -> DiagnosticCode {
        match self {
            Self::SchemaVersionMismatch { .. } => VERIFICATION_WARNING_SCHEMA_MISMATCH_CODE,
        }
    }
}
