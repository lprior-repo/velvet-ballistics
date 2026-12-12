#![forbid(unsafe_code)]

use crate::JournalError;
use crate::error::KeyDecodeError;
use crate::keys::{KeyspaceScanPolicy, decode_storage_key};
use crate::types::{DecodedPreview, PreviewConfig, PreviewPayload, StorageKey};

pub fn preview_keyspace(
    policy: KeyspaceScanPolicy,
    config: PreviewConfig,
    entries: &[(Vec<u8>, Vec<u8>)],
    scratch: &mut Vec<u8>,
) -> Result<DecodedPreview, JournalError> {
    let max_records_val = config.max_records().get();
    let max_bytes_val = config.max_bytes();

    let mut result_entries: Vec<(StorageKey, Vec<u8>, PreviewPayload)> = Vec::new();
    let mut records_yielded: usize = 0;
    let mut bytes_accumulated: u32 = 0;
    let mut truncated = false;
    let total_entries =
        u64::try_from(entries.len()).map_err(|_| JournalError::PayloadTooLarge {
            len: u32::MAX,
            max: u32::MAX,
        })?;

    for (key_bytes, value_bytes) in entries {
        let key = match decode_storage_key(key_bytes) {
            Ok(k) => k,
            Err(err) => match policy {
                KeyspaceScanPolicy::SkipMalformed => continue,
                KeyspaceScanPolicy::FailClosed => {
                    return Err(malformed_to_journal_error(err, key_bytes.len()));
                }
            },
        };

        let payload_len =
            u32::try_from(value_bytes.len()).map_err(|_| JournalError::PayloadTooLarge {
                len: u32::MAX,
                max: u32::MAX,
            })?;

        if records_yielded >= max_records_val {
            truncated = true;
            break;
        }

        let Some(projected) = bytes_accumulated.checked_add(payload_len) else {
            truncated = true;
            break;
        };
        if projected > max_bytes_val {
            truncated = true;
            break;
        }

        bytes_accumulated = projected;
        scratch.clear();
        scratch.extend_from_slice(value_bytes);
        result_entries.push((key, std::mem::take(scratch), PreviewPayload::Raw));
        records_yielded = records_yielded.saturating_add(1);
    }

    Ok(DecodedPreview {
        entries: result_entries,
        total_keyspace_records: total_entries,
        truncated,
    })
}

fn malformed_to_journal_error(err: KeyDecodeError, actual_len: usize) -> JournalError {
    match err {
        KeyDecodeError::KeyLengthMismatch {
            prefix,
            expected,
            actual,
        } => JournalError::MalformedKeyspaceRow {
            prefix,
            expected_len: expected,
            actual_len: actual,
        },
        KeyDecodeError::UnknownPrefix { prefix } => JournalError::MalformedKeyspaceRow {
            prefix,
            expected_len: 0,
            actual_len,
        },
        KeyDecodeError::EmptyKey => JournalError::MalformedKeyspaceRow {
            prefix: 0,
            expected_len: 0,
            actual_len: 0,
        },
        KeyDecodeError::InvalidRunId | KeyDecodeError::ReservedSeqSentinel => {
            JournalError::MalformedKeyspaceRow {
                prefix: 0,
                expected_len: 0,
                actual_len,
            }
        }
    }
}

#[cfg(test)]
#[path = "preview/tests.rs"]
mod tests;
