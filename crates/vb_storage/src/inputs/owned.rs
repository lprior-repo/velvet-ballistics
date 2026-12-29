#![forbid(unsafe_code)]

mod record;
mod retained;
mod submission;
mod wire;

pub use retained::RetainedRunInputs;
pub(in crate::inputs) use submission::SubmissionInputs;

use core::fmt;
use vb_core::root_bundle::OwnedRootBundleError;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum OwnedInputError {
    #[error("unsupported owned input version {version}")]
    UnsupportedVersion { version: u16 },
    #[error("owned input identity mismatch")]
    IdentityMismatch,
    #[error("owned input projection mismatch")]
    ProjectionMismatch,
    #[error("owned input digest mismatch")]
    DigestMismatch,
    #[error("owned input roots are not canonical")]
    NonCanonicalRoots,
    #[error("owned input admission mismatch")]
    AdmissionMismatch,
    #[error("owned input bundle rejected: {0}")]
    Bundle(#[source] OwnedRootBundleError),
}

#[derive(serde::Serialize)]
#[serde(transparent)]
pub struct OwnedRunInputsRecordV1 {
    data: Box<wire::Wire>,
}

impl fmt::Debug for OwnedRunInputsRecordV1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OwnedRunInputsRecordV1")
            .field("run", &self.run())
            .field("artifact_digest", &self.artifact_digest())
            .field("workflow_digest", &self.workflow_digest())
            .field("source_digest", &self.source_digest())
            .field("input_digest", &self.input_digest())
            .field("root_count", &self.roots().len())
            .field("roots", &"<redacted>")
            .field("checkpoint", &"<redacted>")
            .finish()
    }
}

fn require_retained_identity(
    actual: vb_core::RunId,
    expected: vb_core::RunId,
    artifact: bool,
    mode: super::retained_identity::Read,
) -> Result<(), crate::JournalError> {
    use super::retained_identity::{self, Verdict};
    match retained_identity::retained(actual.get(), expected.get(), artifact, mode) {
        Verdict::WrongRun => Err(crate::JournalError::WrongRun { expected, actual }),
        Verdict::Mismatch => Err(OwnedInputError::IdentityMismatch.into()),
        Verdict::Matched => Ok(()),
    }
}
