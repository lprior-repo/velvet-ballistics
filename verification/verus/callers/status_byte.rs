const CALLS: [&str; 2] = ["status_byte::header_status", "status_byte::index_status_allowed"];
#[path = "crates/vb_storage/src/records/status.rs"]
mod status {
impl RunHeaderStatus {
    pub const fn classify(self) -> RunHeaderStatusClass {
        use crate::status_byte::{self, Header};
        let known = match status_byte::header_status(self.0) {
            Header::Pending => KnownRunHeaderStatus::Pending,
            Header::Accepted => KnownRunHeaderStatus::Accepted,
            Header::Active => KnownRunHeaderStatus::Active,
            Header::Finished => KnownRunHeaderStatus::Finished,
            Header::Unknown(raw) => return RunHeaderStatusClass::Unknown(raw),
        };
        RunHeaderStatusClass::Known(known)
    }
}
}
#[path = "crates/vb_storage/src/types/keys.rs"]
mod keys {
impl IndexStatusState {
    pub fn to_u8_checked(self) -> Result<u8, crate::error::JournalError> {
        let byte = self.to_u8();
        if !crate::status_byte::index_status_allowed(
            matches!(self, Self::Other(_)),
            byte,
            crate::constants::MIN_OTHER_STATUS_BYTE,
        ) {
            return Err(crate::error::JournalError::IndexStatusStateCollision {
                byte,
                min: crate::constants::MIN_OTHER_STATUS_BYTE,
            });
        }
        Ok(byte)
    }
}
}
