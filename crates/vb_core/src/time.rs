#![forbid(unsafe_code)]

use std::time::SystemTime;

pub trait TimeSource: Send + Sync {
    fn now_millis(&self) -> Result<u64, TimeError>;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RealTimeSource;

impl TimeSource for RealTimeSource {
    fn now_millis(&self) -> Result<u64, TimeError> {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .map_err(|_| TimeError::BeforeEpoch)
            .and_then(|ms| ms.try_into().map_err(|_| TimeError::Overflow))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeterministicTimeSource {
    millis: u64,
}

impl DeterministicTimeSource {
    #[must_use]
    pub const fn new(millis: u64) -> Self {
        Self { millis }
    }
}

impl TimeSource for DeterministicTimeSource {
    fn now_millis(&self) -> Result<u64, TimeError> {
        Ok(self.millis)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeError {
    BeforeEpoch,
    Overflow,
}

impl core::fmt::Display for TimeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::BeforeEpoch => f.write_str("system time is before UNIX epoch"),
            Self::Overflow => f.write_str("millis_since_epoch overflow"),
        }
    }
}

impl std::error::Error for TimeError {}
