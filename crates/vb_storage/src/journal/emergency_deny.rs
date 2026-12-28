#![forbid(unsafe_code)]

use crate::error::JournalError;

mod marker;
use marker::Marker;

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
