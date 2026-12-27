#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(transparent)]
pub struct RunHeaderStatus(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KnownRunHeaderStatus {
    Pending,
    Accepted,
    Active,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownRunHeaderStatus {
    byte: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunHeaderStatusClass {
    Known(KnownRunHeaderStatus),
    Unknown(u8),
}

impl RunHeaderStatus {
    pub const PENDING: Self = Self(0);
    pub const ACCEPTED: Self = Self(1);
    pub const ACTIVE: Self = Self(2);
    pub const FINISHED: Self = Self(3);

    #[must_use]
    pub const fn from_byte(byte: u8) -> Self {
        Self(byte)
    }

    #[must_use]
    pub const fn as_byte(self) -> u8 {
        self.0
    }

    pub const fn known(self) -> Result<KnownRunHeaderStatus, UnknownRunHeaderStatus> {
        match KnownRunHeaderStatus::try_from_byte(self.0) {
            Some(status) => Ok(status),
            None => Err(UnknownRunHeaderStatus { byte: self.0 }),
        }
    }

    #[must_use]
    pub const fn classify(self) -> RunHeaderStatusClass {
        match KnownRunHeaderStatus::try_from_byte(self.0) {
            Some(status) => RunHeaderStatusClass::Known(status),
            None => RunHeaderStatusClass::Unknown(self.0),
        }
    }
}

impl KnownRunHeaderStatus {
    #[must_use]
    pub const fn as_byte(self) -> u8 {
        match self {
            Self::Pending => 0,
            Self::Accepted => 1,
            Self::Active => 2,
            Self::Finished => 3,
        }
    }

    const fn try_from_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Pending),
            1 => Some(Self::Accepted),
            2 => Some(Self::Active),
            3 => Some(Self::Finished),
            _ => None,
        }
    }
}

impl UnknownRunHeaderStatus {
    #[must_use]
    pub const fn byte(self) -> u8 {
        self.byte
    }
}

impl From<KnownRunHeaderStatus> for RunHeaderStatus {
    fn from(status: KnownRunHeaderStatus) -> Self {
        Self(status.as_byte())
    }
}

impl From<RunHeaderStatus> for u8 {
    fn from(status: RunHeaderStatus) -> Self {
        status.as_byte()
    }
}

impl TryFrom<u8> for KnownRunHeaderStatus {
    type Error = UnknownRunHeaderStatus;

    fn try_from(byte: u8) -> Result<Self, Self::Error> {
        Self::try_from_byte(byte).ok_or(UnknownRunHeaderStatus { byte })
    }
}

#[cfg(test)]
mod run_header_status_tests {
    use super::{
        KnownRunHeaderStatus, RunHeaderStatus, RunHeaderStatusClass, UnknownRunHeaderStatus,
    };

    #[test]
    fn run_header_status_known_bytes_classify_as_known_statuses() {
        let cases = [
            (0, KnownRunHeaderStatus::Pending),
            (1, KnownRunHeaderStatus::Accepted),
            (2, KnownRunHeaderStatus::Active),
            (3, KnownRunHeaderStatus::Finished),
        ];

        for (byte, expected) in cases {
            let status = RunHeaderStatus::from_byte(byte);

            assert_eq!(status.as_byte(), byte);
            assert_eq!(status.known(), Ok(expected));
            assert_eq!(status.classify(), RunHeaderStatusClass::Known(expected));
            assert_eq!(RunHeaderStatus::from(expected).as_byte(), byte);
        }
    }

    #[test]
    fn run_header_status_unknown_byte_returns_typed_error_and_lossless_unknown() {
        let status = RunHeaderStatus::from_byte(255);

        assert_eq!(status.known(), Err(UnknownRunHeaderStatus { byte: 255 }));
        assert_eq!(status.classify(), RunHeaderStatusClass::Unknown(255));
        assert_eq!(status.as_byte(), 255);
    }

    #[test]
    fn run_header_status_known_try_from_rejects_unknown_byte() {
        assert_eq!(
            KnownRunHeaderStatus::try_from(9),
            Err(UnknownRunHeaderStatus { byte: 9 })
        );
    }

    #[test]
    fn unknown_status_byte_is_preserved_by_byte_and_u8_accessors()
    -> crate::test_assertions::TestResult {
        let unknown = match RunHeaderStatus::from_byte(7).known() {
            Err(unknown) => unknown,
            Ok(_) => return Err("status byte 7 must be unknown".into()),
        };
        check_assert_eq!(unknown.byte(), 7);
        check_assert_eq!(u8::from(RunHeaderStatus::from_byte(7)), 7);
        Ok(())
    }

    #[test]
    fn run_header_record_setter_round_trips_typed_status() {
        let mut record = super::super::RunHeaderRecord {
            run: vb_core::RunId::new(7),
            workflow_id: vb_core::WorkflowId::new(3),
            compiled_digest: vb_core::WorkflowDigest::from_bytes(
                [0xAB; crate::constants::DIGEST_BYTES],
            ),
            status: 0,
            accepted_at_ms: 100,
        };
        record.set_run_header_status(RunHeaderStatus::from_byte(2));
        assert_eq!(record.status, 2);
        assert_eq!(
            RunHeaderStatus::from_byte(record.status).known(),
            Ok(KnownRunHeaderStatus::Active)
        );
    }
}
