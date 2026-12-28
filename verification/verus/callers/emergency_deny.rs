const CALLS: [&str; 1] = ["marker::read"];

#[path = "crates/vb_storage/src/journal/emergency_deny.rs"]
mod emergency_deny {
impl crate::journal::FjallJournal {
    pub fn emergency_deny_state(&self) -> Result<EmergencyDenyState, JournalError> {
        let row = self
            .emergency_deny
            .get(EMERGENCY_DENY_KEY)
            .map_err(JournalError::Fjall)?;
        match marker::read(row.as_deref(), EMERGENCY_DENY_VERSION) {
            Marker::Missing => Ok(EmergencyDenyState::Inactive),
            Marker::Active => Ok(EmergencyDenyState::Active),
            Marker::Malformed => Err(JournalError::EmergencyDenyMarkerMalformed),
            Marker::OtherVersion(version) => {
                Err(JournalError::EmergencyDenyMarkerUnsupportedVersion { version })
            }
        }
    }

    pub fn activate_emergency_deny(&self) -> Result<EmergencyDenyState, JournalError> {
        let current = self.emergency_deny_state()?;
        let _ = current;
        let mut batch = self.batch();
        batch.put_emergency_deny()?;
        batch.strict().commit()?;
        Ok(EmergencyDenyState::Active)
    }

}
}
