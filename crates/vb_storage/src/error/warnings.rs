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

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct AdmissionWarnings {
    warnings: Vec<VerificationWarning>,
}

impl AdmissionWarnings {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.warnings.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.warnings.len()
    }

    pub fn push(&mut self, warning: VerificationWarning) {
        self.warnings.push(warning);
    }

    pub fn iter(&self) -> std::slice::Iter<'_, VerificationWarning> {
        self.warnings.iter()
    }
}

impl IntoIterator for AdmissionWarnings {
    type Item = VerificationWarning;
    type IntoIter = std::vec::IntoIter<Self::Item>;

    fn into_iter(self) -> Self::IntoIter {
        self.warnings.into_iter()
    }
}

impl<'a> IntoIterator for &'a AdmissionWarnings {
    type Item = &'a VerificationWarning;
    type IntoIter = std::slice::Iter<'a, VerificationWarning>;

    fn into_iter(self) -> Self::IntoIter {
        self.warnings.iter()
    }
}
