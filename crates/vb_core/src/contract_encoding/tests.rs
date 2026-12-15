use super::*;
use crate::workflow::{ResourceContract, SecretResultPolicy};

#[test]
fn legacy_default_contract_bytes_and_digest_are_stable() {
    let bytes = encode_contract_bytes(&ResourceContract::DEFAULT);
    let expected = concat!(
        "7265736f757263655f636f6e74726163746d61785f737465707310276d61785f736c6f747300046d61785f",
        "636f6e7374616e7473ffff6d61785f6163636573736f727300206d61785f65787072657373696f6e730010",
        "6d61785f657870725f737461636b406d61785f737465705f6275646765745f7065725f7469636b10270000",
        "000000006d61785f7472616e736974696f6e735f7065725f7469636b10270000000000006d61785f696e70",
        "75745f6279746573000010006d61785f6f75747075745f6279746573000004006d61785f626c6f625f6279",
        "74657300000001000000006d61785f6970635f7061796c6f61645f6279746573000010006d61785f726574",
        "72795f617474656d70747303006d61785f66616e6f757440006d61785f636f6c6c6563745f6974656d7300",
        "0400006d61785f71756575655f6465707468000400006d61785f6a6f75726e616c5f62617463685f627974",
        "657300001000616c6c6f77735f7365637265745f726573756c747300"
    );
    assert_eq!(hex_encode(&bytes), expected);
    assert_eq!(
        blake3::hash(&bytes).to_hex().as_str(),
        "4bd79814352278253245f250a0cc9d55f6e94afecf9009b14b0ac50f8b2e8f1c"
    );
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn encode_contract_bytes_is_deterministic() {
    let contract = ResourceContract::DEFAULT;
    let enc1 = encode_contract_bytes(&contract);
    let enc2 = encode_contract_bytes(&contract);
    assert_eq!(
        enc1, enc2,
        "encode_contract_bytes must produce identical output for identical input"
    );
}

#[test]
fn encode_contract_bytes_is_deterministic_for_random_contract() {
    let mut contract = ResourceContract::DEFAULT;
    contract.max_steps = 500;
    contract.max_slots = 64;
    contract.allows_secret_results = SecretResultPolicy::Allow;
    let enc1 = encode_contract_bytes(&contract);
    let enc2 = encode_contract_bytes(&contract);
    assert_eq!(
        enc1, enc2,
        "encode_contract_bytes must be deterministic for any contract"
    );
}

#[test]
fn encode_contract_bytes_contains_all_17_field_tags_in_order()
-> Result<(), Box<dyn std::error::Error>> {
    let contract = ResourceContract::DEFAULT;
    let bytes = encode_contract_bytes(&contract);
    check_condition!(
        bytes
            .windows(b"resource_contract".len())
            .any(|w| w == b"resource_contract"),
        "Must contain 'resource_contract' header"
    );

    let expected_tags: &[&[u8]] = &[
        b"max_steps",
        b"max_slots",
        b"max_constants",
        b"max_accessors",
        b"max_expressions",
        b"max_expr_stack",
        b"max_step_budget_per_tick",
        b"max_transitions_per_tick",
        b"max_input_bytes",
        b"max_output_bytes",
        b"max_blob_bytes",
        b"max_ipc_payload_bytes",
        b"max_retry_attempts",
        b"max_fanout",
        b"max_collect_items",
        b"max_queue_depth",
        b"max_journal_batch_bytes",
        b"allows_secret_results",
    ];

    let mut prev_pos = 0usize;
    for (i, tag) in expected_tags.iter().enumerate() {
        if let Some(pos) = bytes
            .get(prev_pos..)
            .ok_or("tag cursor past end")?
            .windows(tag.len())
            .position(|w| w == *tag)
        {
            prev_pos = prev_pos
                .checked_add(pos)
                .and_then(|p| p.checked_add(tag.len()))
                .ok_or("tag offset overflow")?;
            check_condition!(
                pos < bytes.len(),
                "Tag {} ({}) must be present in encoding output",
                i,
                std::str::from_utf8(tag).unwrap_or("?")
            );
        } else {
            return Err(format!(
                "Tag {}/{} ({}) missing from encode_contract_bytes output",
                i,
                expected_tags.len(),
                std::str::from_utf8(tag).unwrap_or("?")
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn encode_contract_bytes_uses_little_endian_for_max_steps_u16()
-> Result<(), Box<dyn std::error::Error>> {
    let mut contract = ResourceContract::DEFAULT;
    contract.max_steps = 0x0102u16;
    let bytes = encode_contract_bytes(&contract);
    let tag = b"max_steps";
    let tag_pos = bytes
        .windows(tag.len())
        .position(|w| w == tag)
        .ok_or("max_steps tag must be present")?;
    let val_start = tag_pos.checked_add(tag.len()).ok_or("tag end overflow")?;
    let value = bytes.get(val_start..).ok_or("missing value")?;
    check_assert_eq!(
        value.first().copied().ok_or("missing value byte")?,
        0x02,
        "u16 LSB should be first byte"
    );
    check_assert_eq!(
        value.get(1).copied().ok_or("missing value byte")?,
        0x01,
        "u16 MSB should be second byte"
    );
    Ok(())
}

#[test]
fn encode_contract_bytes_uses_little_endian_for_max_transitions_per_tick_u64()
-> Result<(), Box<dyn std::error::Error>> {
    let mut contract = ResourceContract::DEFAULT;
    contract.max_transitions_per_tick = 0x0102_0304_0506_0708u64;
    let bytes = encode_contract_bytes(&contract);
    let tag = b"max_transitions_per_tick";
    let tag_pos = bytes
        .windows(tag.len())
        .position(|w| w == tag)
        .ok_or("max_transitions_per_tick tag must be present")?;
    let val_start = tag_pos.checked_add(tag.len()).ok_or("tag end overflow")?;
    let value = bytes.get(val_start..).ok_or("missing value")?;
    check_assert_eq!(
        value.first().copied().ok_or("missing value byte")?,
        0x08,
        "u64 LSB should be first byte"
    );
    check_assert_eq!(
        value.get(7).copied().ok_or("missing value byte")?,
        0x01,
        "u64 MSB should be last byte"
    );
    Ok(())
}

#[test]
fn encode_contract_bytes_uses_little_endian_for_max_blob_bytes_u64()
-> Result<(), Box<dyn std::error::Error>> {
    let mut contract = ResourceContract::DEFAULT;
    contract.max_blob_bytes = 0xDEADBEEFu64;
    let bytes = encode_contract_bytes(&contract);
    let tag = b"max_blob_bytes";
    let tag_pos = bytes
        .windows(tag.len())
        .position(|w| w == tag)
        .ok_or("max_blob_bytes tag must be present")?;
    let val_start = tag_pos.checked_add(tag.len()).ok_or("tag end overflow")?;
    let value = bytes.get(val_start..).ok_or("missing value")?;
    check_assert_eq!(
        value.first().copied().ok_or("missing value byte")?,
        0xEF,
        "u64 LSB should be first byte"
    );
    check_assert_eq!(value.get(1).copied().ok_or("missing value byte")?, 0xBE);
    check_assert_eq!(value.get(2).copied().ok_or("missing value byte")?, 0xAD);
    check_assert_eq!(value.get(3).copied().ok_or("missing value byte")?, 0xDE);
    Ok(())
}

#[test]
fn encode_contract_bytes_field_tags_are_unique() {
    let _tags: &[&[u8]] = &[
        b"max_steps",
        b"max_slots",
        b"max_constants",
        b"max_accessors",
        b"max_expressions",
        b"max_expr_stack",
        b"max_step_budget_per_tick",
        b"max_transitions_per_tick",
        b"max_input_bytes",
        b"max_output_bytes",
        b"max_blob_bytes",
        b"max_ipc_payload_bytes",
        b"max_retry_attempts",
        b"max_fanout",
        b"max_collect_items",
        b"max_queue_depth",
        b"max_journal_batch_bytes",
        b"allows_secret_results",
    ];

    let all_tags: &[&[u8]] = &[
        b"resource_contract",
        b"max_steps",
        b"max_slots",
        b"max_constants",
        b"max_accessors",
        b"max_expressions",
        b"max_expr_stack",
        b"max_step_budget_per_tick",
        b"max_transitions_per_tick",
        b"max_input_bytes",
        b"max_output_bytes",
        b"max_blob_bytes",
        b"max_ipc_payload_bytes",
        b"max_retry_attempts",
        b"max_fanout",
        b"max_collect_items",
        b"max_queue_depth",
        b"max_journal_batch_bytes",
        b"allows_secret_results",
    ];

    for (i, a) in all_tags.iter().enumerate() {
        for (j, b) in all_tags.iter().enumerate() {
            if i != j {
                assert_ne!(
                    a, b,
                    "Field tags at positions {} and {} must be unique",
                    i, j
                );
            }
        }
    }
}

#[test]
fn encode_contract_bytes_is_injective_for_distinct_contracts() {
    let contract_a = ResourceContract::DEFAULT;
    let mut contract_b = ResourceContract::DEFAULT;
    contract_b.max_steps = contract_b.max_steps.saturating_add(1);
    let enc_a = encode_contract_bytes(&contract_a);
    let enc_b = encode_contract_bytes(&contract_b);
    assert_ne!(
        enc_a, enc_b,
        "Contracts differing in max_steps must produce different encodings"
    );
}

#[test]
fn encode_contract_bytes_differs_when_allows_secret_results_toggled() {
    let mut contract_true = ResourceContract::DEFAULT;
    contract_true.allows_secret_results = SecretResultPolicy::Allow;
    let mut contract_false = ResourceContract::DEFAULT;
    contract_false.allows_secret_results = SecretResultPolicy::Deny;
    let enc_true = encode_contract_bytes(&contract_true);
    let enc_false = encode_contract_bytes(&contract_false);
    assert_ne!(
        enc_true, enc_false,
        "Contracts differing only in allows_secret_results must differ in encoding"
    );
}

#[test]
fn secret_result_policy_serde_matches_legacy_bool_bytes() -> Result<(), Box<dyn std::error::Error>>
{
    let allow_bytes = postcard::to_allocvec(&SecretResultPolicy::Allow)
        .map_err(|error| format!("postcard encode of Allow must succeed: {error:?}"))?;
    let true_bytes = postcard::to_allocvec(&true)
        .map_err(|error| format!("postcard encode of true must succeed: {error:?}"))?;
    check_assert_eq!(
        allow_bytes,
        true_bytes,
        "Allow must serialize exactly as legacy true"
    );
    let deny_bytes = postcard::to_allocvec(&SecretResultPolicy::Deny)
        .map_err(|error| format!("postcard encode of Deny must succeed: {error:?}"))?;
    let false_bytes = postcard::to_allocvec(&false)
        .map_err(|error| format!("postcard encode of false must succeed: {error:?}"))?;
    check_assert_eq!(
        deny_bytes,
        false_bytes,
        "Deny must serialize exactly as legacy false"
    );
    let decoded: SecretResultPolicy = postcard::from_bytes(&allow_bytes)
        .map_err(|error| format!("postcard decode of Allow bytes must succeed: {error:?}"))?;
    check_assert_eq!(decoded, SecretResultPolicy::Allow);
    let decoded: SecretResultPolicy = postcard::from_bytes(&deny_bytes)
        .map_err(|error| format!("postcard decode of Deny bytes must succeed: {error:?}"))?;
    check_assert_eq!(decoded, SecretResultPolicy::Deny);
    Ok(())
}

#[test]
fn encode_contract_bytes_differs_when_two_fields_change() {
    let contract_a = ResourceContract::DEFAULT;
    let mut contract_b = ResourceContract::DEFAULT;
    contract_b.max_steps = 1;
    contract_b.max_slots = 1;
    let enc_a = encode_contract_bytes(&contract_a);
    let enc_b = encode_contract_bytes(&contract_b);
    assert_ne!(
        enc_a, enc_b,
        "Contracts differing in two fields must produce different encodings"
    );
}

#[test]
fn encode_contract_bytes_does_not_panic_for_extreme_contract_values() {
    let mut all_zero = ResourceContract::DEFAULT;
    all_zero.max_steps = 0;
    all_zero.max_slots = 0;
    all_zero.max_constants = 0;
    all_zero.max_accessors = 0;
    all_zero.max_expressions = 0;
    all_zero.max_expr_stack = 0;
    all_zero.max_step_budget_per_tick = 0;
    all_zero.max_transitions_per_tick = 0;
    all_zero.max_input_bytes = 0;
    all_zero.max_output_bytes = 0;
    all_zero.max_blob_bytes = 0;
    all_zero.max_ipc_payload_bytes = 0;
    all_zero.max_retry_attempts = 0;
    all_zero.max_fanout = 0;
    all_zero.max_collect_items = 0;
    all_zero.max_queue_depth = 0;
    all_zero.max_journal_batch_bytes = 0;
    all_zero.allows_secret_results = SecretResultPolicy::Deny;
    let _bytes_all_zero = encode_contract_bytes(&all_zero);

    let mut all_max = ResourceContract::DEFAULT;
    all_max.max_steps = u16::MAX;
    all_max.max_slots = u16::MAX;
    all_max.max_constants = u16::MAX;
    all_max.max_accessors = u16::MAX;
    all_max.max_expressions = u16::MAX;
    all_max.max_expr_stack = u8::MAX;
    all_max.max_step_budget_per_tick = u64::MAX;
    all_max.max_transitions_per_tick = u64::MAX;
    all_max.max_input_bytes = u32::MAX;
    all_max.max_output_bytes = u32::MAX;
    all_max.max_blob_bytes = u64::MAX;
    all_max.max_ipc_payload_bytes = u32::MAX;
    all_max.max_retry_attempts = u16::MAX;
    all_max.max_fanout = u16::MAX;
    all_max.max_collect_items = u32::MAX;
    all_max.max_queue_depth = u32::MAX;
    all_max.max_journal_batch_bytes = u32::MAX;
    all_max.allows_secret_results = SecretResultPolicy::Allow;
    let _bytes_all_max = encode_contract_bytes(&all_max);

    let _bytes_default = encode_contract_bytes(&ResourceContract::DEFAULT);
}

#[test]
fn encode_contract_bytes_output_is_not_empty() {
    let contract = ResourceContract::DEFAULT;
    let bytes = encode_contract_bytes(&contract);
    assert!(
        !bytes.is_empty(),
        "encoded contract bytes must not be empty"
    );
    assert!(
        bytes.len() > 50,
        "encoded contract must contain meaningful data, got {} bytes",
        bytes.len()
    );
}

#[test]
fn encode_contract_bytes_no_tag_is_prefix_of_another_tag() {
    let tags: &[&str] = &[
        "max_steps",
        "max_slots",
        "max_constants",
        "max_accessors",
        "max_expressions",
        "max_expr_stack",
        "max_step_budget_per_tick",
        "max_transitions_per_tick",
        "max_input_bytes",
        "max_output_bytes",
        "max_blob_bytes",
        "max_ipc_payload_bytes",
        "max_retry_attempts",
        "max_fanout",
        "max_collect_items",
        "max_queue_depth",
        "max_journal_batch_bytes",
        "allows_secret_results",
    ];

    for (i, tag) in tags.iter().enumerate() {
        for (j, prefix) in tags.iter().enumerate() {
            if i != j {
                assert!(
                    !tag.starts_with(*prefix),
                    "Tag '{}' must not be a prefix of '{}' (collision risk)",
                    *prefix,
                    tag
                );
            }
        }
    }
}
