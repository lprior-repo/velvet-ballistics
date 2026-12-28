const CALLS: [&str; 1] = ["magic_owner::accepts"];
#[path = "crates/vb_storage/src/records/kind_magic.rs"]
mod kind_magic {
impl RecordKind {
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
}
#[path = "crates/vb_storage/src/codec/validation.rs"]
mod validation {
pub(crate) fn validate_kind_family(magic: u32, kind: u16) -> Result<(), JournalError> {
    match RecordKind::from_id(kind) {
        Some(record_kind) if record_kind.belongs_to_magic(magic) => Ok(()),
        Some(_) => Err(JournalError::RecordKindFamilyMismatch { magic, kind }),
        None => Err(JournalError::UnknownRecordKind { kind }),
    }
}
}
