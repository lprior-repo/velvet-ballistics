#![forbid(unsafe_code)]

use arrayvec::ArrayVec;
use vb_core::RunId;

use crate::{
    JournalError,
    constants::{DIGEST_KEY_BYTES, JOURNAL_KEY_BYTES, PREFIX_RUN_EVENT, RUN_ONLY_KEY_BYTES},
    types::EventSeq,
};

pub fn journal_key(run: RunId, seq: EventSeq) -> Result<[u8; JOURNAL_KEY_BYTES], JournalError> {
    sequenced_run_key(PREFIX_RUN_EVENT, run, seq)
}

pub(crate) fn sequenced_run_key(
    prefix: u8,
    run: RunId,
    seq: EventSeq,
) -> Result<[u8; JOURNAL_KEY_BYTES], JournalError> {
    require_non_zero_run(run)?;
    if seq.get() == u64::MAX {
        return Err(JournalError::SequenceOverflow);
    }
    let mut key = ArrayVec::<u8, JOURNAL_KEY_BYTES>::new();
    key.try_push(prefix)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&run.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&seq.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.into_inner().map_err(|_| JournalError::KeyCapacity)
}

fn run_prefix(run: RunId) -> Result<[u8; 9], JournalError> {
    run_only_key(PREFIX_RUN_EVENT, run)
}

pub(crate) fn digest_key(
    prefix: u8,
    digest: [u8; crate::constants::DIGEST_BYTES],
) -> Result<[u8; DIGEST_KEY_BYTES], JournalError> {
    let mut key = ArrayVec::<u8, DIGEST_KEY_BYTES>::new();
    key.try_push(prefix)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&digest)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.into_inner().map_err(|_| JournalError::KeyCapacity)
}

pub(crate) fn run_only_key(
    prefix: u8,
    run: RunId,
) -> Result<[u8; RUN_ONLY_KEY_BYTES], JournalError> {
    require_non_zero_run(run)?;
    let mut key = ArrayVec::<u8, RUN_ONLY_KEY_BYTES>::new();
    key.try_push(prefix)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&run.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.into_inner().map_err(|_| JournalError::KeyCapacity)
}

#[inline]
pub(crate) fn require_non_zero_run(run: RunId) -> Result<(), JournalError> {
    if !super::key_guard::usable_run(run.get()) {
        return Err(JournalError::InvalidRunId { run });
    }
    Ok(())
}

pub(crate) fn run_prefix_key(run: RunId) -> Result<[u8; 9], JournalError> {
    run_prefix(run)
}
