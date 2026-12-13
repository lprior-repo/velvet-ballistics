#![no_main]
use libfuzzer_sys::fuzz_target;
use vb_core::BoundednessPolicy;
use vb_storage::{
    batch::DEFAULT_JOURNAL_BATCH_BYTE_LIMIT,
    constants::{
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES, MAX_JOURNAL_EVENT_RECORD_BYTES, RECORD_HEADER_LEN,
    },
};

fn fuzz_bridge_value(data: &[u8]) {
    if data.len() < 8 {
        return;
    }
    let policy_bytes: [u8; 8] = match data.get(0..8) {
        Some(slice) => match slice.try_into() {
            Ok(arr) => arr,
            Err(_) => return,
        },
        None => return,
    };
    let policy = u64::from_le_bytes(policy_bytes);
    if policy == 0 || policy > 100_000_000 {
        return;
    }
    let narrowed = match u32::try_from(policy) {
        Ok(value) => value,
        Err(_) => return,
    };
    let bridged = u64::from(narrowed);
    assert_eq!(bridged, policy);
    let limit = DEFAULT_JOURNAL_BATCH_BYTE_LIMIT;
    let attempted = match 0u64.checked_add(bridged) {
        Some(total) => total,
        None => return,
    };
    let storage_reject = attempted > limit;
    let wide_reject = u128::from(bridged) > u128::from(limit);
    assert_eq!(storage_reject, wide_reject);
    let core_max = u64::from(BoundednessPolicy::DEFAULT.absolute_max_journal_batch_bytes);
    assert_eq!(storage_reject, bridged > core_max);
}

fn fuzz_bridge_defaults(_data: &[u8]) {
    let storage_default: u64 = DEFAULT_JOURNAL_BATCH_BYTE_LIMIT;
    let core_policy: u64 = u64::from(BoundednessPolicy::DEFAULT.absolute_max_journal_batch_bytes);
    assert_eq!(storage_default, core_policy);
    let payload_max = u64::from(MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
    assert_eq!(payload_max, storage_default);
    let header = u64::from(RECORD_HEADER_LEN);
    let record = u64::from(MAX_JOURNAL_EVENT_RECORD_BYTES);
    assert_eq!(header.checked_add(payload_max), Some(record));
    assert_eq!(record.checked_sub(storage_default), Some(header));
}

fn fuzz_multiple_events(data: &[u8]) {
    if data.len() < 8 {
        return;
    }
    let encoded_len_bytes: [u8; 8] = match data.get(0..8) {
        Some(slice) => match slice.try_into() {
            Ok(arr) => arr,
            Err(_) => return,
        },
        None => return,
    };
    let encoded_len = u64::from_le_bytes(encoded_len_bytes);
    if encoded_len == 0 || encoded_len > 10_000 {
        return;
    }
    let limit: u64 = DEFAULT_JOURNAL_BATCH_BYTE_LIMIT;
    let max_count = match limit.checked_div(encoded_len) {
        Some(count) => count,
        None => return,
    };
    assert!(max_count > 0);
    let used = match max_count.checked_mul(encoded_len) {
        Some(used) => used,
        None => return,
    };
    assert!(used <= limit);
    let next = match max_count.checked_add(1) {
        Some(next) => next,
        None => return,
    };
    let next_used = u128::from(next).saturating_mul(u128::from(encoded_len));
    assert!(next_used > u128::from(limit));
    let narrowed = match u32::try_from(max_count) {
        Ok(value) => value,
        Err(_) => return,
    };
    assert_eq!(u64::from(narrowed), max_count);
}

fuzz_target!(|data: &[u8]| {
    let (first, rest) = match data.split_first() {
        Some(pair) => pair,
        None => return,
    };
    match first.wrapping_rem(3) {
        0 => fuzz_bridge_value(rest),
        1 => fuzz_bridge_defaults(rest),
        _ => fuzz_multiple_events(rest),
    }
});
