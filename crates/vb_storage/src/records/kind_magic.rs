#![forbid(unsafe_code)]

use super::kind::RecordKind;

impl RecordKind {
    #[must_use]
    pub const fn belongs_to_magic(self, magic: u32) -> bool {
        let owner = match self {
            Self::WorkflowSource => Some(crate::constants::MAGIC_WORKFLOW_SOURCE),
            Self::CompiledIr => Some(crate::constants::MAGIC_COMPILED_ARTIFACT),
            Self::Snapshot => Some(crate::constants::MAGIC_SNAPSHOT),
            Self::Blob => Some(crate::constants::MAGIC_BLOB),
            Self::RunHeader | Self::RunInputs | Self::RunOwnedInputs | Self::IndexUpdate => {
                Some(crate::constants::MAGIC_INDEX_RECORD)
            }
            _ if self.is_journal_event() => Some(crate::constants::MAGIC_JOURNAL_EVENT),
            _ => None,
        };
        crate::magic_owner::accepts(owner, magic)
    }
}
