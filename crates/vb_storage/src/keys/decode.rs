#![forbid(unsafe_code)]

use std::ops::Range;
use vb_core::{ActionId, RunId, WorkflowId};

use crate::{
    JournalError,
    constants::{
        DIGEST_KEY_BYTES, INDEX_ACTION_KEY_BYTES, INDEX_STATUS_KEY_BYTES, INDEX_WORKFLOW_KEY_BYTES,
        JOURNAL_KEY_BYTES, PREFIX_BLOB, PREFIX_COMPILED_IR, PREFIX_INDEX_ACTION,
        PREFIX_INDEX_STATUS, PREFIX_INDEX_WORKFLOW, PREFIX_RUN_CHECKPOINT, PREFIX_RUN_EVENT,
        PREFIX_RUN_HEADER, PREFIX_RUN_SNAPSHOT, PREFIX_WORKFLOW_SOURCE, RUN_ONLY_KEY_BYTES,
    },
    error::KeyDecodeError,
    types::{EventSeq, IndexStatusState, StorageKey},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyPrefix {
    WorkflowSource,
    CompiledIr,
    RunHeader,
    RunEvent,
    RunSnapshot,
    RunCheckpoint,
    Blob,
    IndexStatus,
    IndexWorkflow,
    IndexAction,
}

impl KeyPrefix {
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::WorkflowSource => PREFIX_WORKFLOW_SOURCE,
            Self::CompiledIr => PREFIX_COMPILED_IR,
            Self::RunHeader => PREFIX_RUN_HEADER,
            Self::RunEvent => PREFIX_RUN_EVENT,
            Self::RunSnapshot => PREFIX_RUN_SNAPSHOT,
            Self::RunCheckpoint => PREFIX_RUN_CHECKPOINT,
            Self::Blob => PREFIX_BLOB,
            Self::IndexStatus => PREFIX_INDEX_STATUS,
            Self::IndexWorkflow => PREFIX_INDEX_WORKFLOW,
            Self::IndexAction => PREFIX_INDEX_ACTION,
        }
    }

    #[must_use]
    pub const fn expected_key_len(self) -> usize {
        match self {
            Self::WorkflowSource | Self::CompiledIr | Self::Blob => DIGEST_KEY_BYTES,
            Self::RunHeader => RUN_ONLY_KEY_BYTES,
            Self::RunEvent | Self::RunSnapshot => JOURNAL_KEY_BYTES,
            Self::RunCheckpoint => JOURNAL_KEY_BYTES,
            Self::IndexStatus => INDEX_STATUS_KEY_BYTES,
            Self::IndexWorkflow => INDEX_WORKFLOW_KEY_BYTES,
            Self::IndexAction => INDEX_ACTION_KEY_BYTES,
        }
    }
}

#[doc = r###"```
use vb_storage::keys::{try_key_prefix, KeyPrefix};

assert!(matches!(try_key_prefix(&[0x01]), Ok(KeyPrefix::WorkflowSource)));
assert!(try_key_prefix(&[]).is_err());
assert!(try_key_prefix(&[0xFF]).is_err());
```"###]
pub fn try_key_prefix(bytes: &[u8]) -> Result<KeyPrefix, KeyDecodeError> {
    let &prefix = bytes.first().ok_or(KeyDecodeError::EmptyKey)?;
    match prefix {
        PREFIX_WORKFLOW_SOURCE => Ok(KeyPrefix::WorkflowSource),
        PREFIX_COMPILED_IR => Ok(KeyPrefix::CompiledIr),
        PREFIX_RUN_HEADER => Ok(KeyPrefix::RunHeader),
        PREFIX_RUN_EVENT => Ok(KeyPrefix::RunEvent),
        PREFIX_RUN_SNAPSHOT => Ok(KeyPrefix::RunSnapshot),
        PREFIX_RUN_CHECKPOINT => Ok(KeyPrefix::RunCheckpoint),
        PREFIX_BLOB => Ok(KeyPrefix::Blob),
        PREFIX_INDEX_STATUS => Ok(KeyPrefix::IndexStatus),
        PREFIX_INDEX_WORKFLOW => Ok(KeyPrefix::IndexWorkflow),
        PREFIX_INDEX_ACTION => Ok(KeyPrefix::IndexAction),
        unknown => Err(KeyDecodeError::UnknownPrefix { prefix: unknown }),
    }
}

fn key_length_mismatch(prefix: KeyPrefix, actual: usize) -> KeyDecodeError {
    KeyDecodeError::KeyLengthMismatch {
        prefix: prefix.to_u8(),
        expected: prefix.expected_key_len(),
        actual,
    }
}

fn key_array<const N: usize>(
    bytes: &[u8],
    prefix: KeyPrefix,
    range: Range<usize>,
) -> Result<[u8; N], KeyDecodeError> {
    let slice = bytes
        .get(range)
        .ok_or_else(|| key_length_mismatch(prefix, bytes.len()))?;
    <[u8; N]>::try_from(slice).map_err(|_| key_length_mismatch(prefix, bytes.len()))
}

fn key_byte(bytes: &[u8], prefix: KeyPrefix, index: usize) -> Result<u8, KeyDecodeError> {
    bytes
        .get(index)
        .copied()
        .ok_or_else(|| key_length_mismatch(prefix, bytes.len()))
}

#[doc = r###"```
use vb_storage::keys::decode_storage_key;
use vb_storage::StorageKey;
use vb_core::RunId;

let bytes = [0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x2A];
let expected = StorageKey::RunHeader { run: RunId::new(42) };
assert!(decode_storage_key(&bytes).is_ok_and(|k| k == expected));
```"###]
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

pub fn decode_run_event_key(
    bytes: &[u8],
    expected_run: RunId,
) -> Result<(RunId, EventSeq), JournalError> {
    decode_storage_key(bytes)
        .map_err(|_err| JournalError::MalformedKeyspaceRow {
            prefix: PREFIX_RUN_EVENT,
            expected_len: JOURNAL_KEY_BYTES,
            actual_len: bytes.len(),
        })
        .and_then(|key| match key {
            StorageKey::RunEvent { run, seq } if run == expected_run => Ok((run, seq)),
            StorageKey::RunEvent { .. } => Err(JournalError::MalformedKeyspaceRow {
                prefix: PREFIX_RUN_EVENT,
                expected_len: JOURNAL_KEY_BYTES,
                actual_len: bytes.len(),
            }),
            _ => Err(JournalError::MalformedKeyspaceRow {
                prefix: PREFIX_RUN_EVENT,
                expected_len: JOURNAL_KEY_BYTES,
                actual_len: bytes.len(),
            }),
        })
}

#[cfg(test)]
mod properties {
    use super::*;

    #[test]
    fn all_storage_prefix_bytes() -> crate::test_assertions::TestResult {
        let known = [
            (0x01, KeyPrefix::WorkflowSource),
            (0x02, KeyPrefix::CompiledIr),
            (0x10, KeyPrefix::RunHeader),
            (0x11, KeyPrefix::RunEvent),
            (0x12, KeyPrefix::RunSnapshot),
            (0x20, KeyPrefix::Blob),
            (0x30, KeyPrefix::IndexStatus),
            (0x31, KeyPrefix::IndexWorkflow),
            (0x32, KeyPrefix::IndexAction),
        ];
        check_condition!(matches!(try_key_prefix(&[]), Err(KeyDecodeError::EmptyKey)));
        for byte in u8::MIN..=u8::MAX {
            let expected = known.iter().find(|(code, _)| *code == byte);
            for data in [&[byte][..], &[byte, !byte][..]] {
                match expected {
                    Some((_, kind)) => check_assert_eq!(try_key_prefix(data)?, *kind),
                    None => check_condition!(matches!(try_key_prefix(data),
                        Err(KeyDecodeError::UnknownPrefix { prefix }) if prefix == byte)),
                }
            }
        }
        Ok(())
    }

    #[test]
    fn exact_key_slices() -> crate::test_assertions::TestResult {
        let bytes: Vec<u8> = (0..=32).collect();
        let prefix = KeyPrefix::RunEvent;
        for end in 0..=35 {
            for start in 0..=35 {
                let result = key_array::<8>(&bytes, prefix, start..end);
                if end == start + 8 && end <= bytes.len() {
                    let expected: Vec<u8> = bytes.iter().copied().skip(start).take(8).collect();
                    check_assert_eq!(result?.as_slice(), expected.as_slice());
                } else {
                    check_condition!(matches!(
                        result,
                        Err(KeyDecodeError::KeyLengthMismatch {
                            prefix: 0x11,
                            expected: 17,
                            actual: 33,
                        })
                    ));
                }
            }
        }
        for index in (0..=35).chain([usize::MAX]) {
            let result = key_byte(&bytes, prefix, index);
            if index < bytes.len() {
                check_assert_eq!(result?, u8::try_from(index)?);
            } else {
                check_condition!(matches!(
                    result,
                    Err(KeyDecodeError::KeyLengthMismatch {
                        prefix: 0x11,
                        expected: 17,
                        actual: 33,
                    })
                ));
            }
        }
        Ok(())
    }
}
