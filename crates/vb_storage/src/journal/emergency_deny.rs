#![forbid(unsafe_code)]

use crate::error::JournalError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmergencyDenyState {
    Inactive,
    Active,
}

pub(crate) const EMERGENCY_DENY_KEY: &[u8] = b"active";

pub(crate) const EMERGENCY_DENY_VERSION: u8 = 1;

pub(crate) const EMERGENCY_DENY_ACTIVE_MARKER: [u8; 1] = [EMERGENCY_DENY_VERSION];

impl crate::journal::FjallJournal {
    pub fn emergency_deny_state(&self) -> Result<EmergencyDenyState, JournalError> {
        let result = self
            .emergency_deny
            .get(EMERGENCY_DENY_KEY)
            .map_err(JournalError::Fjall)?;
        let value = match result {
            Some(v) => v,
            None => return Ok(EmergencyDenyState::Inactive),
        };
        if value.len() != 1 {
            return Err(JournalError::EmergencyDenyMarkerMalformed);
        }
        let version = *value
            .first()
            .ok_or(JournalError::EmergencyDenyMarkerMalformed)?;
        if version != EMERGENCY_DENY_VERSION {
            return Err(JournalError::EmergencyDenyMarkerUnsupportedVersion { version });
        }
        Ok(EmergencyDenyState::Active)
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
