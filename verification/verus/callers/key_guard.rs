const CALLS: [&str; 2] = ["key_guard::usable_run", "require_non_zero_run"];
#[path = "crates/vb_storage/src/keys/mod.rs"]
mod key_mod {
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
}
#[path = "crates/vb_storage/src/keys/shape.rs"]
mod key_shape {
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
pub(crate) fn require_non_zero_run(run: RunId) -> Result<(), JournalError> {
    if !super::key_guard::usable_run(run.get()) {
        return Err(JournalError::InvalidRunId { run });
    }
    Ok(())
}
}
#[path = "crates/vb_storage/src/keys/decode.rs"]
mod key_decode {
pub fn decode_storage_key(bytes: &[u8]) -> Result<StorageKey, KeyDecodeError> {
    let prefix = try_key_prefix(bytes)?;
    let expected_len = prefix.expected_key_len();
    if bytes.len() != expected_len {
        return Err(KeyDecodeError::KeyLengthMismatch {
            prefix: prefix.to_u8(),
            expected: expected_len,
            actual: bytes.len(),
        });
    }

    match prefix {
        KeyPrefix::WorkflowSource | KeyPrefix::CompiledIr | KeyPrefix::Blob => {
            let digest = key_array::<{ crate::constants::DIGEST_BYTES }>(
                bytes,
                prefix,
                1..DIGEST_KEY_BYTES,
            )?;
            match prefix {
                KeyPrefix::WorkflowSource => Ok(StorageKey::WorkflowSource { digest }),
                KeyPrefix::CompiledIr => Ok(StorageKey::CompiledIr { digest }),
                _ => Ok(StorageKey::Blob { digest }),
            }
        }
        KeyPrefix::RunHeader => {
            let run_val = u64::from_be_bytes(key_array::<8>(bytes, prefix, 1..9)?);
            if !super::key_guard::usable_run(run_val) {
                return Err(KeyDecodeError::InvalidRunId);
            }
            Ok(StorageKey::RunHeader {
                run: RunId::new(run_val),
            })
        }
        KeyPrefix::RunEvent | KeyPrefix::RunSnapshot | KeyPrefix::RunCheckpoint => {
            let run_val = u64::from_be_bytes(key_array::<8>(bytes, prefix, 1..9)?);
            if !super::key_guard::usable_run(run_val) {
                return Err(KeyDecodeError::InvalidRunId);
            }
            let seq_val = u64::from_be_bytes(key_array::<8>(bytes, prefix, 9..17)?);
            if seq_val == u64::MAX {
                return Err(KeyDecodeError::ReservedSeqSentinel);
            }
            let run = RunId::new(run_val);
            let seq = EventSeq::new(seq_val);
            match prefix {
                KeyPrefix::RunEvent => Ok(StorageKey::RunEvent { run, seq }),
                KeyPrefix::RunSnapshot => Ok(StorageKey::RunSnapshot { run, seq }),
                _ => Ok(StorageKey::RunCheckpoint { run, seq }),
            }
        }
        KeyPrefix::IndexStatus => {
            let state_byte = key_byte(bytes, prefix, 1)?;
            let state = IndexStatusState::from_u8(state_byte);
            let timestamp = u64::from_be_bytes(key_array::<8>(bytes, prefix, 2..10)?);
            let run_val = u64::from_be_bytes(key_array::<8>(bytes, prefix, 10..18)?);
            if !super::key_guard::usable_run(run_val) {
                return Err(KeyDecodeError::InvalidRunId);
            }
            Ok(StorageKey::IndexStatus {
                state,
                timestamp,
                run: RunId::new(run_val),
            })
        }
        KeyPrefix::IndexWorkflow => {
            let workflow_val = u32::from_be_bytes(key_array::<4>(bytes, prefix, 1..5)?);
            let run_val = u64::from_be_bytes(key_array::<8>(bytes, prefix, 5..13)?);
            if !super::key_guard::usable_run(run_val) {
                return Err(KeyDecodeError::InvalidRunId);
            }
            Ok(StorageKey::IndexWorkflow {
                workflow: WorkflowId::new(workflow_val),
                run: RunId::new(run_val),
            })
        }
        KeyPrefix::IndexAction => {
            let action_val = u16::from_be_bytes(key_array::<2>(bytes, prefix, 1..3)?);
            let run_val = u64::from_be_bytes(key_array::<8>(bytes, prefix, 3..11)?);
            if !super::key_guard::usable_run(run_val) {
                return Err(KeyDecodeError::InvalidRunId);
            }
            let step_val = u16::from_be_bytes(key_array::<2>(bytes, prefix, 11..13)?);
            Ok(StorageKey::IndexAction {
                action: ActionId::new(action_val),
                run: RunId::new(run_val),
                step: vb_core::StepIdx::new(step_val),
            })
        }
    }
}
}
