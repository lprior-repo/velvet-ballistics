#![forbid(unsafe_code)]
pub(crate) mod trim_scope;

use arrayvec::ArrayVec;
use vb_core::{ActionId, RunId, WorkflowId};

use crate::{
    JournalError,
    constants::{
        DIGEST_KEY_BYTES, INDEX_ACTION_KEY_BYTES, INDEX_STATUS_KEY_BYTES, INDEX_WORKFLOW_KEY_BYTES,
        JOURNAL_KEY_BYTES, PREFIX_BLOB, PREFIX_COMPILED_IR, PREFIX_INDEX_ACTION,
        PREFIX_INDEX_STATUS, PREFIX_INDEX_WORKFLOW, PREFIX_RUN_CHECKPOINT, PREFIX_RUN_HEADER,
        PREFIX_RUN_SNAPSHOT, PREFIX_WORKFLOW_SOURCE, RUN_ONLY_KEY_BYTES,
    },
    types::{EventSeq, StorageKey},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyspaceScanPolicy {
    #[default]
    FailClosed,
    SkipMalformed,
}

pub fn workflow_source_key(
    digest: [u8; crate::constants::DIGEST_BYTES],
) -> Result<[u8; DIGEST_KEY_BYTES], JournalError> {
    digest_key(PREFIX_WORKFLOW_SOURCE, digest)
}

pub fn compiled_ir_key(
    digest: [u8; crate::constants::DIGEST_BYTES],
) -> Result<[u8; DIGEST_KEY_BYTES], JournalError> {
    digest_key(PREFIX_COMPILED_IR, digest)
}

pub fn run_header_key(run: RunId) -> Result<[u8; RUN_ONLY_KEY_BYTES], JournalError> {
    run_only_key(PREFIX_RUN_HEADER, run)
}

pub fn run_event_key(run: RunId, seq: EventSeq) -> Result<[u8; JOURNAL_KEY_BYTES], JournalError> {
    journal_key(run, seq)
}

pub fn run_snapshot_key(
    run: RunId,
    seq: EventSeq,
) -> Result<[u8; JOURNAL_KEY_BYTES], JournalError> {
    sequenced_run_key(PREFIX_RUN_SNAPSHOT, run, seq)
}

pub fn run_checkpoint_key(
    run: RunId,
    seq: EventSeq,
) -> Result<[u8; JOURNAL_KEY_BYTES], JournalError> {
    sequenced_run_key(PREFIX_RUN_CHECKPOINT, run, seq)
}

pub fn blob_key(
    digest: [u8; crate::constants::DIGEST_BYTES],
) -> Result<[u8; DIGEST_KEY_BYTES], JournalError> {
    digest_key(PREFIX_BLOB, digest)
}

pub fn index_status_key(
    state: crate::types::IndexStatusState,
    timestamp: u64,
    run: RunId,
) -> Result<[u8; INDEX_STATUS_KEY_BYTES], JournalError> {
    require_non_zero_run(run)?;
    let state_byte = state.to_u8_checked()?;
    let mut key = ArrayVec::<u8, INDEX_STATUS_KEY_BYTES>::new();
    key.try_push(PREFIX_INDEX_STATUS)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_push(state_byte)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&timestamp.to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&run.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.into_inner().map_err(|_| JournalError::KeyCapacity)
}

pub fn index_workflow_key(
    workflow: WorkflowId,
    run: RunId,
) -> Result<[u8; INDEX_WORKFLOW_KEY_BYTES], JournalError> {
    require_non_zero_run(run)?;
    let mut key = ArrayVec::<u8, INDEX_WORKFLOW_KEY_BYTES>::new();
    key.try_push(PREFIX_INDEX_WORKFLOW)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&workflow.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&run.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.into_inner().map_err(|_| JournalError::KeyCapacity)
}

pub fn index_action_key(
    action: ActionId,
    run: RunId,
    step: vb_core::StepIdx,
) -> Result<[u8; INDEX_ACTION_KEY_BYTES], JournalError> {
    require_non_zero_run(run)?;
    let mut key = ArrayVec::<u8, INDEX_ACTION_KEY_BYTES>::new();
    key.try_push(PREFIX_INDEX_ACTION)
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&action.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&run.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.try_extend_from_slice(&step.get().to_be_bytes())
        .map_err(|_| JournalError::KeyCapacity)?;
    key.into_inner().map_err(|_| JournalError::KeyCapacity)
}

pub fn encode_key_into(key: &StorageKey, out: &mut Vec<u8>) -> Result<(), JournalError> {
    out.clear();
    match key {
        StorageKey::WorkflowSource { digest } => {
            out.extend_from_slice(&workflow_source_key(*digest)?);
        }
        StorageKey::CompiledIr { digest } => {
            out.extend_from_slice(&compiled_ir_key(*digest)?);
        }
        StorageKey::RunHeader { run } => {
            out.extend_from_slice(&run_header_key(*run)?);
        }
        StorageKey::RunEvent { run, seq } => {
            out.extend_from_slice(&run_event_key(*run, *seq)?);
        }
        StorageKey::RunSnapshot { run, seq } => {
            out.extend_from_slice(&run_snapshot_key(*run, *seq)?);
        }
        StorageKey::RunCheckpoint { run, seq } => {
            out.extend_from_slice(&run_checkpoint_key(*run, *seq)?);
        }
        StorageKey::Blob { digest } => {
            out.extend_from_slice(&blob_key(*digest)?);
        }
        StorageKey::IndexStatus {
            state,
            timestamp,
            run,
        } => {
            out.extend_from_slice(&index_status_key(*state, *timestamp, *run)?);
        }
        StorageKey::IndexWorkflow { workflow, run } => {
            out.extend_from_slice(&index_workflow_key(*workflow, *run)?);
        }
        StorageKey::IndexAction { action, run, step } => {
            out.extend_from_slice(&index_action_key(*action, *run, *step)?);
        }
    }
    Ok(())
}

pub fn encode_key(key: StorageKey) -> Result<Vec<u8>, JournalError> {
    let mut buf = Vec::with_capacity(32);
    encode_key_into(&key, &mut buf)?;
    Ok(buf)
}

mod decode;
mod key_guard;
mod shape;

pub use decode::{KeyPrefix, decode_run_event_key, decode_storage_key, try_key_prefix};
pub use shape::journal_key;
pub(crate) use shape::{
    digest_key, require_non_zero_run, run_only_key, run_prefix_key, sequenced_run_key,
};

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
