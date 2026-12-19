#[test]
fn action_ticket_construction_all_fields_accessible() {
    let ticket = ActionTicket {
        run: RunId::new(999),
        step: StepIdx::new(42),
        seq: SeqNo::new(100),
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 3,
        idempotency_key: 0xDEADBEEF_u128,
        capacity: 10,
        fencing_token: 0,
    };
    assert_eq!(ticket.run, RunId::new(999));
    assert_eq!(ticket.step, StepIdx::new(42));
    assert_eq!(ticket.seq, SeqNo::new(100));
    assert_eq!(ticket.action, ActionId::new(7));
    assert_eq!(ticket.attempt, 3);
    assert_eq!(ticket.idempotency_key, 0xDEADBEEF_u128);
    assert_eq!(ticket.capacity, 10);
}

#[test]
fn action_ticket_with_zero_timeout_via_contract() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ActionContract {
        id: ActionId::new(10),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 512,
        max_output_bytes: 512,
        timeout_ms: 0,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    check_assert_eq!(contract.timeout_ms, 0);
    check_assert_eq!(contract.id, ActionId::new(10));
    Ok(())
}

#[test]
fn action_error_unknown_action_display_message() {
    let error = ActionError::UnknownAction {
        action: ActionId::new(77),
    };
    let msg = error.to_string();
    assert!(
        msg.contains("unknown action"),
        "display must contain 'unknown action', got: {msg}"
    );
    assert!(
        msg.contains("ActionId(77)"),
        "display must contain the action id, got: {msg}"
    );
}

#[test]
fn action_error_timeout_display_via_failure_code() {
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: RetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert_eq!(failure.code, ActionFailureCode::Timeout);
    assert_eq!(failure_code_repr(ActionFailureCode::Timeout), 1);
}

#[test]
fn action_error_payload_too_large_display_contains_both_sizes() {
    let error = ActionError::PayloadTooLarge {
        max_bytes: 100,
        actual_bytes: 250,
    };
    let msg = error.to_string();
    assert!(
        msg.contains("100"),
        "display must contain max_bytes, got: {msg}"
    );
    assert!(
        msg.contains("250"),
        "display must contain actual_bytes, got: {msg}"
    );
}

#[test]
fn action_error_equality_all_variants() {
    assert_eq!(
        ActionError::UnknownAction {
            action: ActionId::new(1)
        },
        ActionError::UnknownAction {
            action: ActionId::new(1)
        }
    );
    assert_eq!(ActionError::InvalidTicket, ActionError::InvalidTicket);
    assert_eq!(
        ActionError::PayloadTooLarge {
            max_bytes: 10,
            actual_bytes: 20
        },
        ActionError::PayloadTooLarge {
            max_bytes: 10,
            actual_bytes: 20
        }
    );
    assert_eq!(
        ActionError::OutputSlotOutOfBounds {
            slot: 3,
            max_slots: 2
        },
        ActionError::OutputSlotOutOfBounds {
            slot: 3,
            max_slots: 2
        }
    );
    assert_eq!(
        ActionError::NonIdempotentReplayBlocked,
        ActionError::NonIdempotentReplayBlocked
    );
    assert_eq!(
        ActionError::CompletionAlreadyRecorded,
        ActionError::CompletionAlreadyRecorded
    );
    assert_eq!(ActionError::QueueFull, ActionError::QueueFull);
    assert_eq!(ActionError::EncodingFailed, ActionError::EncodingFailed);
    assert_eq!(ActionError::DispatchFailed, ActionError::DispatchFailed);
}

#[test]
fn action_error_inequality_different_variants() {
    let a = ActionError::QueueFull;
    let b = ActionError::EncodingFailed;
    assert_ne!(a, b);
}

#[test]
fn action_id_creation_and_equality() {
    let id_a = ActionId::new(42);
    let id_b = ActionId::new(42);
    let id_c = ActionId::new(43);
    assert_eq!(id_a, id_b);
    assert_ne!(id_a, id_c);
    assert_eq!(id_a.get(), 42);
}

#[test]
fn action_id_max_value() {
    let id = ActionId::new(u16::MAX);
    assert_eq!(id.get(), u16::MAX);
}

#[test]
fn action_contract_fields_and_required_capabilities() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ActionContract {
        id: ActionId::new(5),
        name: ActionName::new("test-action")?,
        input_slot_count: 3,
        output_slot_count: 2,
        max_input_bytes: 4096,
        max_output_bytes: 2048,
        timeout_ms: 30_000,
        idempotency: Idempotency::IdempotentExternal,
        side_effect: SideEffect::Writes,
        retry_safety: RetrySafety::KeyRequired,
        required_capabilities: Box::new([Capability::new(
            String::from("file_read").into_boxed_str(),
            ActionId::new(5),
        )]),
    };
    check_assert_eq!(contract.id, ActionId::new(5));
    check_assert_eq!(contract.input_slot_count, 3);
    check_assert_eq!(contract.output_slot_count, 2);
    check_assert_eq!(contract.max_input_bytes, 4096);
    check_assert_eq!(contract.max_output_bytes, 2048);
    check_assert_eq!(contract.timeout_ms, 30_000);
    check_assert_eq!(contract.idempotency, Idempotency::IdempotentExternal);
    check_assert_eq!(contract.side_effect, SideEffect::Writes);
    check_assert_eq!(contract.retry_safety, RetrySafety::KeyRequired);
    check_assert_eq!(contract.required_capabilities.len(), 1);
    Ok(())
}

#[test]
fn action_contract_default_like_values() -> Result<(), Box<dyn std::error::Error>> {
    let contract = ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("test-action")?,
        input_slot_count: 0,
        output_slot_count: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        timeout_ms: 0,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    check_assert_eq!(contract.id, ActionId::new(0));
    check_assert_eq!(contract.input_slot_count, 0);
    check_assert_eq!(contract.output_slot_count, 0);
    check_condition!(contract.required_capabilities.is_empty());
    Ok(())
}

fn deterministic_rand_u16_bounded(n: u16, iter: u32, site_id: u32) -> Result<u16, &'static str> {
    let mut x = iter.wrapping_mul(1664525).wrapping_add(1013904223);
    x = x ^ (x >> 13);
    x = x.wrapping_mul(1664525).wrapping_add(1013904223);
    x = x ^ (x >> 17);
    x = x ^ (x >> 5);
    let combined = x.wrapping_mul(31).wrapping_add(site_id);
    let [lo, hi, ..] = combined.to_le_bytes();
    u16::from_le_bytes([lo, hi])
        .checked_rem(n)
        .ok_or("zero random bound")
}

#[test]
fn test_key_computation_deterministic() -> Result<(), String> {
    use crate::ids::{ActionId, RunId, SeqNo};

    for iter in 0..1000u32 {
        let run = RunId::new(u64::from(deterministic_rand_u16_bounded(64, iter, 0)?));
        let seq = SeqNo::new(u64::from(deterministic_rand_u16_bounded(64, iter, 1)?));
        let action = ActionId::new(deterministic_rand_u16_bounded(16, iter, 2)?);

        let key1 = compute_action_idempotency_key(run, 1, seq, action);
        let key2 = compute_action_idempotency_key(run, 1, seq, action);

        check_assert_eq!(key1, key2, "key computation must be deterministic");
    }
    Ok(())
}

#[test]
fn test_canonical_key_validates() -> Result<(), String> {
    for iter in 0..1000u32 {
        let run = RunId::new(u64::from(deterministic_rand_u16_bounded(64, iter, 10)?));
        let seq = SeqNo::new(u64::from(deterministic_rand_u16_bounded(64, iter, 11)?));
        let action = ActionId::new(deterministic_rand_u16_bounded(16, iter, 12)?);

        let canonical_key = compute_action_idempotency_key(run, 1, seq, action);

        let canonical_ticket = ActionTicket {
            run,
            step: StepIdx::new(deterministic_rand_u16_bounded(4, iter, 13)?),
            seq,
            action,
            run_attempt: 1,
            attempt: deterministic_rand_u16_bounded(3, iter, 14)?
                .checked_add(1)
                .ok_or("fixture overflow")?,
            idempotency_key: canonical_key,
            capacity: deterministic_rand_u16_bounded(5, iter, 15)?
                .checked_add(1)
                .ok_or("fixture overflow")?,
            fencing_token: 0,
        };
        check_condition!(
            action_ticket_has_valid_key(canonical_ticket),
            "canonical key must validate"
        );

        let wrong_ticket = ActionTicket {
            idempotency_key: canonical_key.wrapping_add(1),
            ..canonical_ticket
        };
        check_condition!(
            !action_ticket_has_valid_key(wrong_ticket),
            "wrong key must reject"
        );
    }
    Ok(())
}

#[test]
fn action_ticket_postcard_roundtrip_preserves_idempotency_key()
-> Result<(), Box<dyn std::error::Error>> {
    let run = RunId::new(0x0123_4567_89AB_CDEF_u64);
    let step = StepIdx::new(0x00C3);
    let seq = SeqNo::new(0x0042_1337_9000_0001_u64);
    let action = ActionId::new(0x07B7);
    let idempotency_key = compute_action_idempotency_key(run, 1, seq, action);
    let original = ActionTicket {
        run,
        step,
        seq,
        action,
        run_attempt: 1,
        attempt: 2,
        idempotency_key,
        capacity: 5,
        fencing_token: 0,
    };

    let bytes = postcard::to_allocvec(&original)
        .map_err(|error| format!("postcard encode must succeed: {error:?}"))?;
    let decoded: ActionTicket = postcard::from_bytes(&bytes)
        .map_err(|error| format!("postcard decode must succeed: {error:?}"))?;

    check_assert_eq!(
        decoded,
        original,
        "ActionTicket postcard roundtrip must preserve every field"
    );

    check_assert_eq!(
        decoded.idempotency_key,
        original.idempotency_key,
        "ActionTicket.idempotency_key must survive postcard roundtrip"
    );

    check_condition!(
        action_ticket_has_valid_key(decoded),
        "decoded ticket must still satisfy the canonical-key invariant"
    );
    Ok(())
}

#[test]
fn action_ticket_postcard_roundtrip_at_idempotency_key_boundaries()
-> Result<(), Box<dyn std::error::Error>> {
    for &key in &[
        0u128,
        1u128,
        0xDEAD_BEEF_CAFE_F00D_1234_5678_9ABC_DEF0_u128,
        u128::MAX,
    ] {
        let original = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(1),
            action: ActionId::new(1),
            run_attempt: 1,
            attempt: 1,
            idempotency_key: key,
            capacity: 1,
            fencing_token: 0,
        };
        let bytes = postcard::to_allocvec(&original)
            .map_err(|error| format!("postcard encode must succeed: {error:?}"))?;
        let decoded: ActionTicket = postcard::from_bytes(&bytes)
            .map_err(|error| format!("postcard decode must succeed: {error:?}"))?;
        check_assert_eq!(
            decoded.idempotency_key,
            key,
            "idempotency_key boundary value 0x{key:032X} must survive roundtrip"
        );
        check_assert_eq!(
            decoded,
            original,
            "all fields must survive boundary roundtrip"
        );
    }
    Ok(())
}

fn identity_ticket() -> ActionTicket {
    ActionTicket {
        run: RunId::new(0x0100_0000_0000_0001),
        step: StepIdx::new(0x0202),
        seq: SeqNo::new(0x0300_0000_0000_0003),
        action: ActionId::new(0x0404),
        run_attempt: 5,
        attempt: 6,
        idempotency_key: 0x0500_0000_0000_0005_0600_0000_0000_0006,
        capacity: 7,
        fencing_token: 8,
    }
}

fn assert_single_field_change_splits_invocation(
    base: ActionTicket,
    changed: ActionTicket,
    detail: &str,
) {
    assert!(
        !base.same_invocation(&changed),
        "{detail} must split the invocation in the forward direction"
    );
    assert!(
        !changed.same_invocation(&base),
        "{detail} must split the invocation in the reverse direction"
    );
}

#[test]
fn same_invocation_accepts_identical_tickets() {
    let base = identity_ticket();
    let copy = identity_ticket();
    assert!(
        base.same_invocation(&copy),
        "identical tickets must share the same invocation identity"
    );
    assert!(
        copy.same_invocation(&base),
        "identity comparison must be symmetric for identical tickets"
    );
}

#[test]
fn same_invocation_accepts_when_only_fencing_token_differs() {
    let base = identity_ticket();
    let refenced = ActionTicket {
        fencing_token: 9,
        ..base
    };
    assert!(
        base.same_invocation(&refenced),
        "a fencing-token-only change must preserve invocation identity"
    );
    assert!(
        refenced.same_invocation(&base),
        "fencing-token exclusion from identity must be symmetric"
    );
}

#[test]
fn same_invocation_rejects_when_run_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        run: RunId::new(0x0100_0000_0000_0002),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed run");
}

#[test]
fn same_invocation_rejects_when_step_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        step: StepIdx::new(0x0203),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed step");
}

#[test]
fn same_invocation_rejects_when_seq_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        seq: SeqNo::new(0x0300_0000_0000_0004),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed seq");
}

#[test]
fn same_invocation_rejects_when_action_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        action: ActionId::new(0x0405),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed action");
}

#[test]
fn same_invocation_rejects_when_run_attempt_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        run_attempt: 6,
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed run_attempt");
}

#[test]
fn same_invocation_rejects_when_attempt_differs() {
    let base = identity_ticket();
    let changed = ActionTicket { attempt: 7, ..base };
    assert_single_field_change_splits_invocation(base, changed, "changed attempt");
}

#[test]
fn same_invocation_rejects_when_idempotency_key_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        idempotency_key: 0x0500_0000_0000_0005_0600_0000_0000_0007,
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed idempotency_key");
}

#[test]
fn same_invocation_rejects_when_capacity_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        capacity: 8,
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed capacity");
}

#[test]
fn compute_action_idempotency_key_matches_independently_derived_golden_vectors() {
    let vectors: [(u64, u16, u64, u16, u128); 6] = [
        (1, 1, 1, 1, 0xE76E6E0FD371B0DD50CB9629C545F3D3u128),
        (
            0x1234_5678_9ABC_DEF0,
            0xABCD,
            0x0FED_CBA9_8765_4321,
            0x1357,
            0x18A94713D19DB82C4475CA8EE3F6D63Fu128,
        ),
        (
            u64::MAX,
            u16::MAX,
            u64::MAX,
            u16::MAX,
            0xCB1F982EB029257CE060AB09B6810C2Du128,
        ),
        (7, 3, 11, 13, 0xFEEE022C4317D7ED2B9FFCC91208F09Bu128),
        (7, 4, 11, 13, 0x1433C23CE458D77589EE2DF5533C6C61u128),
        (0, 0, 0, 0, 0u128),
    ];
    for (run, run_attempt, seq, action, golden) in vectors {
        let computed = compute_action_idempotency_key(
            RunId::new(run),
            run_attempt,
            SeqNo::new(seq),
            ActionId::new(action),
        );
        assert_eq!(
            computed, golden,
            "golden mismatch for run={run} run_attempt={run_attempt} seq={seq} action={action}"
        );
    }
}

#[test]
fn issued_ticket_carries_golden_wraparound_idempotency_key() {
    let spec = NewActionTicket {
        run: RunId::new(u64::MAX),
        step: StepIdx::new(0),
        seq: SeqNo::new(u64::MAX),
        action: ActionId::new(u16::MAX),
        run_attempt: u16::MAX,
        attempt: 0,
        idempotency_key: 0xCB1F982EB029257CE060AB09B6810C2Du128,
        capacity: 0,
        fencing_token: 0,
    };
    let issued = issue_action_ticket(spec);
    assert_eq!(
        issued.idempotency_key, 0xCB1F982EB029257CE060AB09B6810C2Du128,
        "issued ticket must carry the independently derived wraparound golden key"
    );
    assert!(
        action_ticket_has_valid_key(issued),
        "issued golden ticket must satisfy the canonical-key invariant"
    );

    let refenced = issue_action_ticket(NewActionTicket {
        fencing_token: 1,
        ..spec
    });
    assert_eq!(
        refenced.idempotency_key, issued.idempotency_key,
        "idempotency key must stay stable across identical issuance inputs"
    );
    assert!(
        issued.same_invocation(&refenced),
        "re-fenced identical issuance must remain the same invocation"
    );
}

fn identity_ticket() -> ActionTicket {
    ActionTicket {
        run: RunId::new(0x0100_0000_0000_0001),
        step: StepIdx::new(0x0202),
        seq: SeqNo::new(0x0300_0000_0000_0003),
        action: ActionId::new(0x0404),
        run_attempt: 5,
        attempt: 6,
        idempotency_key: 0x0500_0000_0000_0005_0600_0000_0000_0006,
        capacity: 7,
        fencing_token: 8,
    }
}

fn assert_single_field_change_splits_invocation(
    base: ActionTicket,
    changed: ActionTicket,
    detail: &str,
) {
    assert!(
        !base.same_invocation(&changed),
        "{detail} must split the invocation in the forward direction"
    );
    assert!(
        !changed.same_invocation(&base),
        "{detail} must split the invocation in the reverse direction"
    );
}

#[test]
fn same_invocation_accepts_identical_tickets() {
    let base = identity_ticket();
    let copy = identity_ticket();
    assert!(
        base.same_invocation(&copy),
        "identical tickets must share the same invocation identity"
    );
    assert!(
        copy.same_invocation(&base),
        "identity comparison must be symmetric for identical tickets"
    );
}

#[test]
fn same_invocation_accepts_when_only_fencing_token_differs() {
    let base = identity_ticket();
    let refenced = ActionTicket {
        fencing_token: 9,
        ..base
    };
    assert!(
        base.same_invocation(&refenced),
        "a fencing-token-only change must preserve invocation identity"
    );
    assert!(
        refenced.same_invocation(&base),
        "fencing-token exclusion from identity must be symmetric"
    );
}

#[test]
fn same_invocation_rejects_when_run_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        run: RunId::new(0x0100_0000_0000_0002),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed run");
}

#[test]
fn same_invocation_rejects_when_step_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        step: StepIdx::new(0x0203),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed step");
}

#[test]
fn same_invocation_rejects_when_seq_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        seq: SeqNo::new(0x0300_0000_0000_0004),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed seq");
}

#[test]
fn same_invocation_rejects_when_action_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        action: ActionId::new(0x0405),
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed action");
}

#[test]
fn same_invocation_rejects_when_run_attempt_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        run_attempt: 6,
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed run_attempt");
}

#[test]
fn same_invocation_rejects_when_attempt_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        attempt: 7,
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed attempt");
}

#[test]
fn same_invocation_rejects_when_idempotency_key_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        idempotency_key: 0x0500_0000_0000_0005_0600_0000_0000_0007,
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed idempotency_key");
}

#[test]
fn same_invocation_rejects_when_capacity_differs() {
    let base = identity_ticket();
    let changed = ActionTicket {
        capacity: 8,
        ..base
    };
    assert_single_field_change_splits_invocation(base, changed, "changed capacity");
}

#[test]
fn compute_action_idempotency_key_matches_independently_derived_golden_vectors() {
    let vectors: [(u64, u16, u64, u16, u128); 6] = [
        (1, 1, 1, 1, 0xE76E6E0FD371B0DD50CB9629C545F3D3u128),
        (
            0x1234_5678_9ABC_DEF0,
            0xABCD,
            0x0FED_CBA9_8765_4321,
            0x1357,
            0x18A94713D19DB82C4475CA8EE3F6D63Fu128,
        ),
        (u64::MAX, u16::MAX, u64::MAX, u16::MAX, 0xCB1F982EB029257CE060AB09B6810C2Du128),
        (7, 3, 11, 13, 0xFEEE022C4317D7ED2B9FFCC91208F09Bu128),
        (7, 4, 11, 13, 0x1433C23CE458D77589EE2DF5533C6C61u128),
        (0, 0, 0, 0, 0u128),
    ];
    for (run, run_attempt, seq, action, golden) in vectors {
        let computed = compute_action_idempotency_key(
            RunId::new(run),
            run_attempt,
            SeqNo::new(seq),
            ActionId::new(action),
        );
        assert_eq!(
            computed, golden,
            "golden mismatch for run={run} run_attempt={run_attempt} seq={seq} action={action}"
        );
    }
}

#[test]
fn issued_ticket_carries_golden_wraparound_idempotency_key() {
    let spec = NewActionTicket {
        run: RunId::new(u64::MAX),
        step: StepIdx::new(0),
        seq: SeqNo::new(u64::MAX),
        action: ActionId::new(u16::MAX),
        run_attempt: u16::MAX,
        attempt: 0,
        idempotency_key: 0xCB1F982EB029257CE060AB09B6810C2Du128,
        capacity: 0,
        fencing_token: 0,
    };
    let issued = issue_action_ticket(spec);
    assert_eq!(
        issued.idempotency_key,
        0xCB1F982EB029257CE060AB09B6810C2Du128,
        "issued ticket must carry the independently derived wraparound golden key"
    );
    assert!(
        action_ticket_has_valid_key(issued),
        "issued golden ticket must satisfy the canonical-key invariant"
    );

    let refenced = issue_action_ticket(NewActionTicket {
        fencing_token: 1,
        ..spec
    });
    assert_eq!(
        refenced.idempotency_key, issued.idempotency_key,
        "idempotency key must stay stable across identical issuance inputs"
    );
    assert!(
        issued.same_invocation(&refenced),
        "re-fenced identical issuance must remain the same invocation"
    );
}
