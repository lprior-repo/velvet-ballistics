#![forbid(unsafe_code)]

use std::num::NonZeroUsize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageLimits {
    pub max_journal_event_payload_bytes: u32,
}

impl StorageLimits {
    pub const DEFAULT: Self = Self {
        max_journal_event_payload_bytes: crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DurabilityProfile {
    Volatile,
    Journaled,
    Strict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyspaceProfile {
    Hot,
    Cold,
    Blob,
}

pub fn keyspace_options_for(kind: KeyspaceProfile) -> fjall::KeyspaceCreateOptions {
    use fjall::config::{BloomConstructionPolicy, FilterPolicy, FilterPolicyEntry};

    match kind {
        KeyspaceProfile::Hot => fjall::KeyspaceCreateOptions::default()
            .filter_policy(FilterPolicy::all(FilterPolicyEntry::Bloom(
                BloomConstructionPolicy::BitsPerKey(10.0),
            )))
            .expect_point_read_hits(false),
        KeyspaceProfile::Cold => fjall::KeyspaceCreateOptions::default().with_kv_separation(Some(
            fjall::KvSeparationOptions::default().separation_threshold(4096),
        )),
        KeyspaceProfile::Blob => fjall::KeyspaceCreateOptions::default().with_kv_separation(Some(
            fjall::KvSeparationOptions::default().separation_threshold(1024),
        )),
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[repr(transparent)]
pub struct EventSeq(u64);

impl EventSeq {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(0);
    pub const MAX: Self = Self(u64::MAX);
}

#[cfg(kani)]
impl kani::Arbitrary for EventSeq {
    fn any() -> Self {
        Self::new(kani::any())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct JournalQueueCapacity(NonZeroUsize);

impl JournalQueueCapacity {
    #[must_use]
    pub const fn new(value: NonZeroUsize) -> Self {
        Self(value)
    }

    pub fn try_from_usize(value: usize) -> Result<Self, crate::JournalError> {
        NonZeroUsize::new(value)
            .map(Self::new)
            .ok_or(crate::JournalError::QueueCapacity)
    }

    #[must_use]
    pub const fn get(self) -> usize {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct JournalBatchSize(NonZeroUsize);

impl JournalBatchSize {
    #[must_use]
    pub const fn new(value: NonZeroUsize) -> Self {
        Self(value)
    }

    pub fn try_from_usize(value: usize) -> Result<Self, crate::JournalError> {
        NonZeroUsize::new(value)
            .map(Self::new)
            .ok_or(crate::JournalError::QueueCapacity)
    }

    #[must_use]
    pub const fn get(self) -> usize {
        self.0.get()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalWriterQueueProfileCounts {
    pub journaled: usize,
    pub strict: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalWriterFlushReport {
    pub drained: usize,
    pub written: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FjallConfig {
    pub cache_size_bytes: u64,
}

impl FjallConfig {
    pub const MIN_CACHE_SIZE_BYTES: u64 = 1 << 20;

    pub const MAX_CACHE_SIZE_BYTES: u64 = 64 << 30;

    #[must_use]
    pub const fn try_new(cache_size_bytes: u64) -> Option<Self> {
        if cache_size_bytes < Self::MIN_CACHE_SIZE_BYTES
            || cache_size_bytes > Self::MAX_CACHE_SIZE_BYTES
        {
            return None;
        }
        Some(Self { cache_size_bytes })
    }

    #[must_use]
    pub const fn cache_size_bytes(self) -> u64 {
        self.cache_size_bytes
    }
}

impl Default for FjallConfig {
    fn default() -> Self {
        Self {
            cache_size_bytes: 268_435_456,
        }
    }
}

mod keys;

pub use keys::{IndexStatusState, RecordEnvelope, RecordHeader, StorageKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewConfig {
    max_records: NonZeroUsize,
    max_bytes: u32,
}

impl PreviewConfig {
    pub fn new(max_records: usize, max_bytes: u32) -> Result<Self, crate::JournalError> {
        let max_records =
            NonZeroUsize::new(max_records).ok_or(crate::JournalError::QueueCapacity)?;
        Ok(Self {
            max_records,
            max_bytes,
        })
    }

    #[must_use]
    pub const fn max_records(&self) -> NonZeroUsize {
        self.max_records
    }

    #[must_use]
    pub const fn max_bytes(&self) -> u32 {
        self.max_bytes
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPreview {
    pub entries: Vec<(StorageKey, Vec<u8>, PreviewPayload)>,
    pub total_keyspace_records: u64,
    pub truncated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewPayload {
    Raw,
}

#[cfg(flux)]
pub mod flux_sequence;
