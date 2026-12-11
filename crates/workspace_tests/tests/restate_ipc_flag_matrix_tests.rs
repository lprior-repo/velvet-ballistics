#![forbid(unsafe_code)]
//! IPC command flag matrix tests — vb-39jp
//!
//! Exhaustive test coverage for IPC command flag roundtrip and
//! reserved-bit validation across all 11 v1 commands.
//!
//! ## Test Plan Reference
//! - 22 behaviors identified
//! - 39 test functions (6 proptest, 14 integration, 9 unit, 2 error taxonomy,
//!   8 additional regression/matrix tests)
//! - 14 scenarios executable immediately
//! - 8 formerly GAP-blocked scenarios, now implemented and enabled
//!
//! ## GAP Context
//!
//! | Gap | Artifact | Status |
//! |-----|----------|--------|
//! | GAP-1 | `CommandFlags` struct with `validate()`, `valid_mask()`, `as_u16()` | Implemented |
//! | GAP-2 | `IpcError::InvalidCommandFlags { command, flags }` variant | Implemented |
//! | GAP-3 | `IpcError::ReservedBitsSet { command, actual, reserved_mask }` variant | Implemented |
//! | GAP-4 | Diagnostic codes `0x3023`, `0x3024` | Implemented |
//! | GAP-5 | Flag validation wired into `IpcFrameHeader::decode()` | Implemented |
//! | GAP-6 | Exhaustive match arm updates for new error variants | Implemented |
//!
//! The GAP-blocked tests are now implemented and enabled.

use std::num::NonZeroUsize;
#[allow(unused_imports)]
use vb_core::DiagnosticCode;
use vb_ipc::{
    CommandFlags, IPC_HEADER_LEN, IPC_MAGIC, IPC_VERSION, IpcCommand, IpcError, IpcFrameHeader,
    MaxPayloadBytes,
};

/// Default max payload bytes in u32. Mirrors `MaxPayloadBytes::DEFAULT` (1 MiB)
/// which has a `pub(crate)` getter inaccessible from workspace tests.
const DEFAULT_MAX_PAYLOAD: u32 = 1_048_576;

// Most tests read masks from production `CommandFlags`. The contract §2.2
// literals are pinned independently by `CONTRACT_VALID_MASKS` below
// (transcribed from the Kani reference model in kani_flag_validation.rs)
// and checked by B-FLAG-009, so a drift in either side fails here.

/// All 11 IPC v1 commands in declaration order.
const ALL_COMMANDS: [IpcCommand; 11] = [
    IpcCommand::SubmitRun,
    IpcCommand::SubmitRunInline,
    IpcCommand::CancelRun,
    IpcCommand::InspectRun,
    IpcCommand::ListEvents,
    IpcCommand::AnswerAsk,
    IpcCommand::CompleteAction,
    IpcCommand::FailAction,
    IpcCommand::DrainTrace,
    IpcCommand::Health,
    IpcCommand::Shutdown,
];

/// Commands with a zero valid mask (accept no flags). Contract §2.2.
const ZERO_MASK_COMMANDS: [IpcCommand; 6] = [
    IpcCommand::CancelRun,
    IpcCommand::AnswerAsk,
    IpcCommand::CompleteAction,
    IpcCommand::FailAction,
    IpcCommand::Health,
    IpcCommand::Shutdown,
];

/// Commands with a non-zero valid mask (accept flags). Contract §2.2.
const NONZERO_MASK_COMMANDS: [IpcCommand; 5] = [
    IpcCommand::SubmitRun,
    IpcCommand::SubmitRunInline,
    IpcCommand::InspectRun,
    IpcCommand::ListEvents,
    IpcCommand::DrainTrace,
];

/// Contract §2.2 valid mask per command, as literals transcribed from the
/// Kani reference model (`valid_mask_model` in kani_flag_validation.rs).
/// Deliberately not derived from production `CommandFlags`: B-FLAG-009
/// compares production against this table, so either side drifting fails.
const CONTRACT_VALID_MASKS: [(IpcCommand, u16); 11] = [
    (IpcCommand::SubmitRun, 0x00FF),
    (IpcCommand::SubmitRunInline, 0x00FF),
    (IpcCommand::CancelRun, 0x0000),
    (IpcCommand::InspectRun, 0x0003),
    (IpcCommand::ListEvents, 0x00FF),
    (IpcCommand::AnswerAsk, 0x0000),
    (IpcCommand::CompleteAction, 0x0000),
    (IpcCommand::FailAction, 0x0000),
    (IpcCommand::DrainTrace, 0x0007),
    (IpcCommand::Health, 0x0000),
    (IpcCommand::Shutdown, 0x0000),
];

// ============================================================================
// Helper: build raw 24-byte header manually
// ============================================================================

/// Builds a raw 24-byte IPC header from individual fields.
/// This bypasses `encode()` for testing decode-specific error paths
/// where we need precise control over every byte (e.g., reserved field
/// non-zero, unknown command IDs, invalid flags).
fn raw_header_bytes(
    magic: u32,
    version: u16,
    command: u16,
    flags: u16,
    reserved: u16,
    correlation: u64,
    payload_len: u32,
) -> Result<[u8; IPC_HEADER_LEN], IpcError> {
    let mut bytes = Vec::with_capacity(IPC_HEADER_LEN);
    bytes.extend_from_slice(&magic.to_le_bytes());
    bytes.extend_from_slice(&version.to_le_bytes());
    bytes.extend_from_slice(&command.to_le_bytes());
    bytes.extend_from_slice(&flags.to_le_bytes());
    bytes.extend_from_slice(&reserved.to_le_bytes());
    bytes.extend_from_slice(&correlation.to_le_bytes());
    bytes.extend_from_slice(&payload_len.to_le_bytes());

    <[u8; IPC_HEADER_LEN]>::try_from(bytes.as_slice()).map_err(|_| IpcError::HeaderEncodeFailed)
}

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

/// Builds a valid raw header with specified flags for a given command.
fn raw_header_with_flags(
    command: IpcCommand,
    flags: u16,
    reserved: u16,
) -> Result<[u8; IPC_HEADER_LEN], String> {
    raw_header_bytes(
        IPC_MAGIC,
        IPC_VERSION,
        command.as_u16(),
        flags,
        reserved,
        0,
        0,
    )
    .map_err(err)
}

/// Builds a valid raw header for a command with given command_id and flags.
fn raw_header_cmd_id(command_id: u16, flags: u16) -> Result<[u8; IPC_HEADER_LEN], String> {
    raw_header_bytes(IPC_MAGIC, IPC_VERSION, command_id, flags, 0, 0, 0).map_err(err)
}

// ============================================================================
// Section A: Proptest strategies
// ============================================================================
//
// Strategy helpers are kept inline in proptest functions for locality.
// All random generation uses `rand::rng()` with `random()`/`random_range()`
// from rand 0.9.

// ============================================================================
// Section B: Proptest properties (6)
// ============================================================================

/// PO-VB39JP-001, PO-VB39JP-002, PO-VB39JP-003:
/// For any command and any low-byte flags (current decoder accepts all),
/// encode→decode preserves all 4 header fields bit-exact.
///
/// NOTE: Flags are generated within each command's valid mask, since
/// decode now rejects flags outside the mask.
#[cfg(not(kani))]
#[test]
fn proptest_header_roundtrip_preserves_all_fields() -> Result<(), String> {
    // Run deterministic random sampling: 1000 cases.
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    // Use a fixed seed for determinism.
    let mut rng = StdRng::seed_from_u64(0xDEAD_BEEF_CAFE_BABE);

    for _ in 0..1000 {
        // Select random command
        let cmd_idx: usize = rng.random_range(0..11);
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;

        // Generate flags within low byte only (0x00..=0xFF)
        let flags: u16 = rng.random_range(0..=CommandFlags::valid_mask(command));

        // Generate correlation: any u64
        let correlation: u64 = rng.random();

        // Generate payload_len: 0..=DEFAULT
        let payload_len: u32 = rng.random_range(0..=(DEFAULT_MAX_PAYLOAD));

        let header = IpcFrameHeader::new(command, flags, correlation, payload_len);
        let encoded = header.encode().map_err(err)?;

        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

        assert_eq!(
            decoded.command, command,
            "command mismatch: {:?} vs {:?} for flags={:#06x} corr={} plen={}",
            decoded.command, command, flags, correlation, payload_len
        );
        assert_eq!(
            decoded.flags, flags,
            "flags mismatch: {:#06x} vs {:#06x} for command {:?}",
            decoded.flags, flags, command
        );
        assert_eq!(
            decoded.correlation, correlation,
            "correlation mismatch: {} vs {} for command {:?}",
            decoded.correlation, correlation, command
        );
        assert_eq!(
            decoded.payload_len, payload_len,
            "payload_len mismatch: {} vs {} for command {:?}",
            decoded.payload_len, payload_len, command
        );
    }
    Ok(())
}

/// PO-VB39JP-006 through PO-VB39JP-012:
/// For every command, if raw flags have bits outside the command's
/// valid mask or in the reserved global mask, decode returns Err
/// with the correct error variant.
///
/// (new error variants), and GAP-5 (decode integration).
#[test]
fn proptest_decode_rejects_invalid_flags_per_command() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        for &test_flag in &[0x0000_u16, 0x0001, 0x00FF, 0x0100, 0xFF00, 0xFF01, 0xFFFF] {
            let header_bytes = raw_header_with_flags(*command, test_flag, 0)?;
            let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
            if (test_flag & CommandFlags::reserved_global_mask()) != 0 {
                assert_eq!(
                    result,
                    Err(IpcError::ReservedBitsSet {
                        command: *command,
                        actual: test_flag,
                        reserved_mask: CommandFlags::reserved_global_mask(),
                    }),
                    "command={:?} flags={:#06x}",
                    command,
                    test_flag
                );
            } else if (test_flag & !CommandFlags::valid_mask(*command)) != 0 {
                assert_eq!(
                    result,
                    Err(IpcError::InvalidCommandFlags {
                        command: *command,
                        flags: test_flag,
                    }),
                    "command={:?} flags={:#06x}",
                    command,
                    test_flag
                );
            } else {
                let decoded = result.map_err(err)?;
                assert_eq!(decoded.command, *command);
                assert_eq!(decoded.flags, test_flag);
            }
        }
    }
    Ok(())
}

/// PO-VB39JP-020, PO-VB39JP-021:
/// For any valid header, two encode→decode cycles produce identical
/// decoded headers (idempotent roundtrip).
#[test]
fn proptest_idempotent_header_encode_decode_roundtrip() -> Result<(), String> {
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let mut rng = StdRng::seed_from_u64(0xCAFE_FADE_FEED_FACE);

    for _ in 0..500 {
        let cmd_idx: usize = rng.random_range(0..11);
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;
        let flags: u16 = rng.random_range(0..=CommandFlags::valid_mask(command));
        let correlation: u64 = rng.random();
        let payload_len: u32 = rng.random_range(0..=(DEFAULT_MAX_PAYLOAD));

        let header = IpcFrameHeader::new(command, flags, correlation, payload_len);

        // First encode → decode
        let encoded1 = header.encode().map_err(err)?;
        let decoded1 = IpcFrameHeader::decode(&encoded1, MaxPayloadBytes::DEFAULT).map_err(err)?;

        // Second encode → decode from the first decoded header
        let encoded2 = decoded1.encode().map_err(err)?;
        let decoded2 = IpcFrameHeader::decode(&encoded2, MaxPayloadBytes::DEFAULT).map_err(err)?;

        assert_eq!(
            decoded1, decoded2,
            "idempotent roundtrip failed: first decode {:?} != second decode {:?}",
            decoded1, decoded2
        );
    }
    Ok(())
}

/// PO-VB39JP-019:
/// `IpcFrameHeader::encode()` always returns `Ok` for any structurally
/// valid header, even with flags=0xFFFF (reserved + invalid bits set).
/// This verifies the trust boundary: encode does not reject, decode does.
#[test]
fn proptest_encode_succeeds_for_any_flags_value() -> Result<(), String> {
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let mut rng = StdRng::seed_from_u64(0xFEED_FACE_CAFE_BABE);

    for _ in 0..500 {
        let cmd_idx: usize = rng.random_range(0..11);
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;
        // Generate ANY u16 flags value — full range including reserved bits
        let flags: u16 = rng.random();
        let correlation: u64 = rng.random();
        let payload_len: u32 = rng.random_range(0..=(DEFAULT_MAX_PAYLOAD));

        let header = IpcFrameHeader::new(command, flags, correlation, payload_len);

        // Encode must never fail for flags-only invalidity.
        let encoded = header.encode();
        assert!(
            encoded.is_ok(),
            "encode must succeed for any flags value: command={:?} flags={:#06x}",
            command,
            flags
        );

        let bytes = encoded.map_err(err)?;

        // Verify the flag bytes at offset 8..10 match the original flags.
        let encoded_flags = u16::from_le_bytes([bytes[8], bytes[9]]);
        assert_eq!(
            encoded_flags, flags,
            "encoded flags at offset 8..10 must match input: expected {:#06x}, got {:#06x}",
            flags, encoded_flags
        );
    }
    Ok(())
}

/// PO-VB39JP-015:
/// For every command, `valid_mask(C) & reserved_global_mask == 0`.
/// This is an enumeration over all 11 commands, not random generation.
#[test]
fn proptest_valid_mask_is_disjoint_from_reserved_global_mask() {
    for command in &ALL_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let intersection = mask & CommandFlags::reserved_global_mask();
        assert_eq!(
            intersection,
            0,
            "valid_mask({:?})={:#06x} must be disjoint from reserved_global_mask={:#06x}, got intersection={:#06x}",
            command,
            mask,
            CommandFlags::reserved_global_mask(),
            intersection
        );
    }
}

/// PO-VB39JP-022:
/// When both reserved field (offset 10..12) is non-zero AND flags are
/// invalid, `ReservedNonZero` is returned — NOT a flag error.
/// This tests the current decode precedence order.
#[test]
fn proptest_decode_reserved_field_error_takes_precedence_over_flag_error() -> Result<(), String> {
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let mut rng = StdRng::seed_from_u64(0xBEEF_DEAD_FADE_CAFE);

    for _ in 0..200 {
        let cmd_idx: usize = rng.random_range(0..11);
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;

        // Flags with at least one invalid aspect (reserved bit or outside mask)
        let flags: u16 = loop {
            let f: u16 = rng.random();
            if (f & CommandFlags::reserved_global_mask()) != 0
                || (f & !CommandFlags::valid_mask(command)) != 0
            {
                break f;
            }
        };

        // Reserved field non-zero (any non-zero u16)
        let reserved: u16 = loop {
            let r: u16 = rng.random();
            if r != 0 {
                break r;
            }
        };

        let header_bytes = raw_header_with_flags(command, flags, reserved)?;

        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);

        // Must be ReservedNonZero, NOT a flag error.
        assert_eq!(
            result,
            Err(IpcError::ReservedNonZero { actual: reserved }),
            "ReservedNonZero must take precedence over flag errors: command={:?} flags={:#06x} reserved={:#06x}",
            command,
            flags,
            reserved
        );
    }
    Ok(())
}

// ============================================================================
// Section C: Flag validation unit tests (9 functions)
// ============================================================================

/// B-FLAG-001: CommandFlags::validate returns Ok(CommandFlags(0)) when
/// raw flags equal zero for any command.
///
#[test]
fn validate_zero_flags_succeeds_for_all_11_commands() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let result = CommandFlags::validate(*command, 0x0000);
        assert!(
            result.is_ok(),
            "zero flags should be valid for {:?}",
            command
        );
        assert_eq!(result.map_err(err)?.as_u16(), 0);
    }
    Ok(())
}

/// B-FLAG-002: CommandFlags::validate returns Ok when flags are within
/// the command's valid mask and no reserved bits.
///
#[test]
fn validate_accepts_flags_within_valid_mask_for_each_command() -> Result<(), String> {
    for command in &NONZERO_MASK_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let mut test_flags = vec![0x0001_u16];
        if mask >= 0x00FF {
            test_flags.push(0x00FF);
            test_flags.push(0x0055);
        } else {
            test_flags.push(mask);
        }
        for &f in &test_flags {
            assert_eq!(
                f & !mask,
                0,
                "test flag {:#06x} must be within mask {:#06x} for {:?} (setup)",
                f,
                mask,
                command
            );
            let result = CommandFlags::validate(*command, f);
            assert!(
                result.is_ok(),
                "flags {:#06x} should be valid for {:?}",
                f,
                command
            );
            assert_eq!(result.map_err(err)?.as_u16(), f);
        }
    }
    assert_eq!(
        CommandFlags::validate(IpcCommand::SubmitRun, 0x0001)
            .map_err(err)?
            .as_u16(),
        0x0001
    );
    assert_eq!(
        CommandFlags::validate(IpcCommand::InspectRun, 0x0001)
            .map_err(err)?
            .as_u16(),
        0x0001
    );
    assert_eq!(
        CommandFlags::validate(IpcCommand::DrainTrace, 0x0004)
            .map_err(err)?
            .as_u16(),
        0x0004
    );
    Ok(())
}

/// B-FLAG-003: CommandFlags::validate returns Err(ReservedBitsSet) when
/// raw flags contain any bit in the global reserved mask (0xFF00),
/// regardless of command.
///
#[test]
fn validate_returns_reserved_bits_set_for_all_11_commands() {
    for command in &ALL_COMMANDS {
        for &reserved_flag in &[0x0100_u16, 0x8000, 0xFF00, 0x0F00] {
            assert_eq!(
                CommandFlags::validate(*command, reserved_flag),
                Err(IpcError::ReservedBitsSet {
                    command: *command,
                    actual: reserved_flag,
                    reserved_mask: 0xFF00,
                })
            );
        }
    }
}

/// B-FLAG-004: CommandFlags::validate returns Err(InvalidCommandFlags)
/// when raw flags contain bits outside the command's valid mask but no
/// reserved bits.
///
#[test]
fn validate_returns_invalid_command_flags_when_flags_outside_valid_mask() {
    for command in &ALL_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let invalid_flags: Vec<u16> = if mask == 0 {
            vec![0x0001_u16, 0x0002, 0x00FF, 0x0055]
        } else if mask == 0x0001 {
            vec![0x0002_u16]
        } else if mask == 0x0003 {
            vec![0x0004_u16]
        } else if mask == 0x0007 {
            vec![0x0008_u16]
        } else {
            vec![]
        };
        for &f in &invalid_flags {
            assert_eq!(
                CommandFlags::validate(*command, f),
                Err(IpcError::InvalidCommandFlags {
                    command: *command,
                    flags: f,
                }),
                "command={:?} flags={:#06x}",
                command,
                f
            );
        }
    }
}

/// B-FLAG-005: Reserved-bit check takes precedence over valid-mask check.
/// Any bit in 0xFF00 → ReservedBitsSet, even if other low-byte bits are
/// also invalid per the command's mask.
///
#[test]
fn validate_returns_reserved_bits_set_not_invalid_command_flags_when_both_conditions_apply() {
    assert_eq!(
        CommandFlags::validate(IpcCommand::Health, 0xFF01),
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::Health,
            actual: 0xFF01,
            reserved_mask: 0xFF00,
        })
    );
    for command in &ALL_COMMANDS {
        assert_eq!(
            CommandFlags::validate(*command, 0xFF01),
            Err(IpcError::ReservedBitsSet {
                command: *command,
                actual: 0xFF01,
                reserved_mask: 0xFF00,
            }),
            "reserved check must fire first for {:?}",
            command
        );
    }
}

/// B-FLAG-006: Commands with valid_mask == 0x0000 reject ANY non-zero
/// flag value as InvalidCommandFlags (when no reserved bits are set).
///
#[test]
fn validate_rejects_every_nonzero_flag_for_zero_mask_commands() {
    for command in &ZERO_MASK_COMMANDS {
        assert_eq!(CommandFlags::valid_mask(*command), 0);
        for &flag in &[0x0001_u16, 0x0002, 0x00FF, 0x0055] {
            assert_eq!(
                CommandFlags::validate(*command, flag),
                Err(IpcError::InvalidCommandFlags {
                    command: *command,
                    flags: flag,
                }),
                "command={:?} flags={:#06x}",
                command,
                flag
            );
        }
    }
}

/// B-FLAG-007: valid_mask(command) & reserved_global_mask == 0 for
/// every command (masks are disjoint). INV-6 from contract §1.5.
#[test]
fn valid_mask_and_reserved_global_mask_are_disjoint_for_all_commands() {
    for command in &ALL_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let intersection = mask & CommandFlags::reserved_global_mask();
        assert_eq!(
            intersection,
            0,
            "INV-6 violation: valid_mask({:?})={:#06x} & reserved_global_mask={:#06x} = {:#06x} (expected 0)",
            command,
            mask,
            CommandFlags::reserved_global_mask(),
            intersection
        );
    }
}

/// B-FLAG-008: CommandFlags::as_u16() returns the exact raw flags value
/// passed to a successful validate() call.
///
#[test]
fn command_flags_as_u16_returns_the_validated_value() -> Result<(), String> {
    let flags = CommandFlags::validate(IpcCommand::SubmitRunInline, 0x00FF).map_err(err)?;
    assert_eq!(flags.as_u16(), 0x00FF);
    let flags = CommandFlags::validate(IpcCommand::Health, 0).map_err(err)?;
    assert_eq!(flags.as_u16(), 0);
    Ok(())
}

/// B-FLAG-009: `CommandFlags::valid_mask` equals the contract §2.2 literal
/// for every command, and `reserved_global_mask` is 0xFF00. Expected
/// values come from `CONTRACT_VALID_MASKS`, transcribed from the Kani
/// reference model rather than read from production, so this test pins
/// the contract values independently of the code under test.
#[test]
fn valid_mask_matches_contract_section_2_2_literals_for_all_commands() {
    assert_eq!(
        CommandFlags::reserved_global_mask(),
        0xFF00,
        "reserved_global_mask must be the contract §2.1 literal 0xFF00"
    );
    for (command, expected) in CONTRACT_VALID_MASKS {
        assert_eq!(
            CommandFlags::valid_mask(command),
            expected,
            "valid_mask({command:?}) must be the contract §2.2 literal {expected:#06x}"
        );
    }
}

// ============================================================================
// Section D: Error taxonomy unit tests (2 functions)
// ============================================================================

/// B-ERROR-001: IpcError::InvalidCommandFlags returns diagnostic code
/// 0x3023, the Display impl contains "invalid flags", the command
/// name, and the flags value.
///
#[test]
fn invalid_command_flags_error_returns_diagnostic_code_0x3023() {
    let err = IpcError::InvalidCommandFlags {
        command: IpcCommand::Health,
        flags: 0x0001,
    };
    assert_eq!(err.diagnostic_code(), DiagnosticCode::new(0x3023));
    let msg = format!("{err}");
    assert!(
        msg.contains("invalid flags"),
        "message must contain 'invalid flags': {msg}"
    );
    assert!(
        msg.contains("Health"),
        "message must contain command name: {msg}"
    );
    assert!(
        msg.contains("0x0001"),
        "message must contain flags value: {msg}"
    );
    assert_eq!(
        err.runtime_code(),
        Some(IpcError::IPC_FRAME_INVALID_RUNTIME_CODE)
    );
}

/// B-ERROR-002: IpcError::ReservedBitsSet returns diagnostic code
/// 0x3024, the Display impl contains "reserved", the command name,
/// the actual value, and the mask.
///
#[test]
fn reserved_bits_set_error_returns_diagnostic_code_0x3024() {
    let err = IpcError::ReservedBitsSet {
        command: IpcCommand::Shutdown,
        actual: 0x8000,
        reserved_mask: 0xFF00,
    };
    assert_eq!(err.diagnostic_code(), DiagnosticCode::new(0x3024));
    let msg = format!("{err}");
    assert!(
        msg.contains("reserved"),
        "message must contain 'reserved': {msg}"
    );
    assert!(
        msg.contains("Shutdown"),
        "message must contain command name: {msg}"
    );
    assert!(
        msg.contains("0x8000"),
        "message must contain actual value: {msg}"
    );
    assert!(
        msg.contains("0xff00"),
        "message must contain reserved_mask: {msg}"
    );
    assert_eq!(
        err.runtime_code(),
        Some(IpcError::IPC_FRAME_INVALID_RUNTIME_CODE)
    );
}

/// B-ERROR-003: the two flag-validation variants emit registered codes
/// under IPC symbolic names, distinct from RUNTIME_TIMEOUT (0x300F)
/// and RUNTIME_BUDGET_EXHAUSTED (0x3010), which previously shared
/// those numbers.
#[test]
fn ipc_flag_error_codes_are_registered_under_ipc_symbolic_names() {
    use std::str::FromStr;
    use vb_core::SymbolicCode;
    use vb_core::diagnostic::{numeric_to_symbolic, symbolic_to_numeric};
    let invalid = IpcError::InvalidCommandFlags {
        command: IpcCommand::Health,
        flags: 0x0001,
    };
    let reserved = IpcError::ReservedBitsSet {
        command: IpcCommand::Shutdown,
        actual: 0x8000,
        reserved_mask: 0xFF00,
    };
    assert_eq!(invalid.diagnostic_code(), DiagnosticCode::new(0x3023));
    assert_eq!(reserved.diagnostic_code(), DiagnosticCode::new(0x3024));
    assert_eq!(
        invalid
            .diagnostic_code()
            .symbolic_code()
            .map(SymbolicCode::as_str),
        Some("IPC_INVALID_COMMAND_FLAGS")
    );
    assert_eq!(
        reserved
            .diagnostic_code()
            .symbolic_code()
            .map(SymbolicCode::as_str),
        Some("IPC_RESERVED_BITS_SET")
    );
    assert_eq!(
        symbolic_to_numeric("IPC_INVALID_COMMAND_FLAGS"),
        Some(0x3023)
    );
    assert_eq!(symbolic_to_numeric("IPC_RESERVED_BITS_SET"), Some(0x3024));
    assert_eq!(
        numeric_to_symbolic(0x3023),
        Some("IPC_INVALID_COMMAND_FLAGS")
    );
    assert_eq!(numeric_to_symbolic(0x3024), Some("IPC_RESERVED_BITS_SET"));
    assert_eq!(
        SymbolicCode::from_static("IPC_INVALID_COMMAND_FLAGS").and_then(SymbolicCode::numeric_code),
        Some(0x3023)
    );
    assert_eq!(
        SymbolicCode::from_static("IPC_RESERVED_BITS_SET").and_then(SymbolicCode::numeric_code),
        Some(0x3024)
    );
    assert_eq!(
        DiagnosticCode::from_str("E3023"),
        Ok(DiagnosticCode::new(0x3023))
    );
    assert_eq!(
        DiagnosticCode::from_str("E3024"),
        Ok(DiagnosticCode::new(0x3024))
    );
    assert_eq!(
        DiagnosticCode::new(0x300F)
            .symbolic_code()
            .map(SymbolicCode::as_str),
        Some("RUNTIME_TIMEOUT")
    );
    assert_eq!(
        DiagnosticCode::new(0x3010)
            .symbolic_code()
            .map(SymbolicCode::as_str),
        Some("RUNTIME_BUDGET_EXHAUSTED")
    );
}

// ============================================================================
// Section E: Header roundtrip integration tests (8 scenarios, 9 functions)
// ============================================================================

/// B-ROUNDTRIP-001:
/// IpcFrameHeader roundtrip preserves all fields when encoding a Health
/// command with zero flags and zero payload, then decoding.
#[test]
fn health_command_header_with_zero_payload_roundtrips() -> Result<(), String> {
    // Given: a frame with command=Health, flags=0x0000, correlation=42, payload_len=0
    let header = IpcFrameHeader::new(IpcCommand::Health, 0x0000, 42, 0);

    // When: the frame is encoded to 24 bytes and decoded back
    let encoded = header.encode().map_err(err)?;
    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

    // Then: all fields are preserved exactly
    assert_eq!(decoded.command, IpcCommand::Health);
    assert_eq!(decoded.flags, 0x0000);
    assert_eq!(decoded.correlation, 42);
    assert_eq!(decoded.payload_len, 0);
    Ok(())
}

/// B-ROUNDTRIP-002:
/// IpcFrameHeader roundtrip preserves all fields when encoding a
/// SubmitRunInline command with valid flags at mask boundary and
/// payload length at max bound.
#[test]
fn submit_run_inline_command_header_with_payload_len_at_bound_roundtrips() -> Result<(), String> {
    // Given: SubmitRunInline, flags=0x00FF (valid mask max), correlation=u64::MAX,
    //        payload_len=MaxPayloadBytes::DEFAULT
    let max_payload = DEFAULT_MAX_PAYLOAD;
    let header = IpcFrameHeader::new(IpcCommand::SubmitRunInline, 0x00FF, u64::MAX, max_payload);

    // When
    let encoded = header.encode().map_err(err)?;
    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

    // Then
    assert_eq!(decoded.command, IpcCommand::SubmitRunInline);
    assert_eq!(decoded.flags, 0x00FF);
    assert_eq!(decoded.correlation, u64::MAX);
    assert_eq!(decoded.payload_len, max_payload);
    Ok(())
}

/// B-ROUNDTRIP-003:
/// All 11 IPC command variants roundtrip through encode→decode with
/// command-appropriate valid flags. Zero-mask commands use flags=0x0000.
/// Non-zero-mask commands use their maximum valid flag value.
#[test]
fn all_11_ipc_commands_roundtrip_header_with_valid_flags() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        // Use the maximum valid flag for this command (or 0 for zero-mask)
        let flags: u16 = if mask > 0 { mask } else { 0x0000 };
        let correlation = u64::from(command.as_u16());

        let header = IpcFrameHeader::new(*command, flags, correlation, 0);

        let encoded = header.encode().map_err(err)?;
        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

        assert_eq!(
            decoded.command, *command,
            "command mismatch for {:?} with flags={:#06x}",
            command, flags
        );
        assert_eq!(
            decoded.flags, flags,
            "flags mismatch for {:?}: expected {:#06x}, got {:#06x}",
            command, flags, decoded.flags
        );
        assert_eq!(
            decoded.correlation, correlation,
            "correlation mismatch for {:?}",
            command
        );
        assert_eq!(
            decoded.payload_len, 0,
            "payload_len mismatch for {:?}",
            command
        );
    }
    Ok(())
}

/// B-ROUNDTRIP-004:
/// Header flag bits roundtrip unchanged at extreme values (0x0000,
/// minimum non-zero, and maximum) for each command that accepts flags.
#[test]
fn header_flag_bits_roundtrip_at_zero_min_and_max_for_each_command() -> Result<(), String> {
    for command in &NONZERO_MASK_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let test_flags: Vec<u16> = {
            let mut v = vec![0x0000_u16];
            if mask > 0 {
                v.push(0x0001_u16); // minimum non-zero
                v.push(mask); // maximum allowed
            }
            v
        };

        for &flags in &test_flags {
            let header = IpcFrameHeader::new(*command, flags, 0, 0);
            let encoded = header.encode().map_err(err)?;
            let decoded =
                IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

            assert_eq!(
                decoded.flags, flags,
                "flag bit identity lost for {:?}: expected {:#06x}, got {:#06x}",
                command, flags, decoded.flags
            );
            assert_eq!(
                decoded.command, *command,
                "command mismatch for {:?} with flags={:#06x}",
                command, flags
            );
        }
    }
    Ok(())
}

/// B-ROUNDTRIP-005:
/// encode() does not reject any flags value, even those that would be
/// rejected at decode (trust boundary). Tests that flags=0xFFFF
/// (all bits set) encodes successfully and places the correct bytes
/// at offset 8..10 in little-endian.
#[test]
fn encode_accepts_all_flags_bits_even_those_rejected_at_decode() -> Result<(), String> {
    // Given: a header with command=Health, flags=0xFFFF (all bits set,
    //        which would be rejected at decode once flag validation exists)
    let header = IpcFrameHeader::new(IpcCommand::Health, 0xFFFF, 0, 0);

    // When: encode() is called
    let encoded = header.encode();

    // Then: encode succeeds
    assert!(
        encoded.is_ok(),
        "encode must succeed even with flags=0xFFFF"
    );

    let bytes = encoded.map_err(err)?;

    // And: the encoded bytes at offset 8..10 contain 0xFFFF in little-endian
    assert_eq!(
        bytes.len(),
        IPC_HEADER_LEN,
        "encoded header must be 24 bytes"
    );
    let actual_flags = u16::from_le_bytes([bytes[8], bytes[9]]);
    assert_eq!(
        actual_flags, 0xFFFF,
        "encoded flags at offset 8..10 must be 0xFFFF LE, got {:#06x}",
        actual_flags
    );
    Ok(())
}

/// B-ROUNDTRIP-006:
/// IpcFrameHeader decodes successfully when payload length is zero for
/// commands that allow zero payload (Health, Shutdown).
#[test]
fn decode_accepts_payload_len_zero_for_commands_that_allow_it() -> Result<(), String> {
    let test_commands = [IpcCommand::Health, IpcCommand::Shutdown];

    for &command in &test_commands {
        let header = IpcFrameHeader::new(command, 0x0000, 1, 0);
        let encoded = header.encode().map_err(err)?;
        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

        assert_eq!(
            decoded.command, command,
            "command mismatch for {:?}",
            command
        );
        assert_eq!(
            decoded.payload_len, 0,
            "payload_len must be 0 for {:?}",
            command
        );
        assert_eq!(
            decoded.flags, 0x0000,
            "flags must be 0x0000 for {:?}",
            command
        );
    }
    Ok(())
}

/// B-ROUNDTRIP-007:
/// IpcFrameHeader decodes successfully when payload length equals
/// MaxPayloadBytes::DEFAULT (boundary value).
#[test]
fn decode_accepts_payload_len_equal_to_max_bound() -> Result<(), String> {
    let max_payload = DEFAULT_MAX_PAYLOAD;

    // Given: SubmitRunInline with payload_len = MaxPayloadBytes::DEFAULT
    let header = IpcFrameHeader::new(IpcCommand::SubmitRunInline, 0x0000, 1, max_payload);

    let encoded = header.encode().map_err(err)?;

    // When: decoding
    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);

    // Then: decode succeeds with exact payload_len
    assert!(
        decoded.is_ok(),
        "decode must succeed for payload_len={} (MaxPayloadBytes::DEFAULT)",
        max_payload
    );
    let decoded = decoded.map_err(err)?;
    assert_eq!(
        decoded.payload_len, max_payload,
        "payload_len must equal max bound: expected {}, got {}",
        max_payload, decoded.payload_len
    );
    assert_eq!(decoded.command, IpcCommand::SubmitRunInline);
    Ok(())
}

/// B-ROUNDTRIP-008:
/// Header encode→decode is idempotent: two cycles produce identical
/// headers. Tested for all 11 commands with valid flags.
#[test]
fn header_encode_decode_is_idempotent_for_valid_headers() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let flags: u16 = if mask > 0 { mask } else { 0x0000 };
        let correlation = u64::from(command.as_u16()).saturating_mul(7);

        let header = IpcFrameHeader::new(*command, flags, correlation, 0);

        // Cycle 1
        let enc1 = header.encode().map_err(err)?;
        let dec1 = IpcFrameHeader::decode(&enc1, MaxPayloadBytes::DEFAULT).map_err(err)?;

        // Cycle 2 — re-encode the decoded header and decode again
        let enc2 = dec1.encode().map_err(err)?;
        let dec2 = IpcFrameHeader::decode(&enc2, MaxPayloadBytes::DEFAULT).map_err(err)?;

        assert_eq!(
            dec1, dec2,
            "idempotent roundtrip failed for {:?}: first={:?}, second={:?}",
            command, dec1, dec2
        );
    }
    Ok(())
}

/// flags=0xFFFF encodes but decode rejects it with ReservedBitsSet,
/// since every high-byte bit is reserved.
#[test]
fn header_decode_rejects_flags_ffff_with_reserved_bits_set() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0xFFFF, 99, 0);
    let encoded = header.encode().map_err(err)?;
    assert_eq!(
        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::Health,
            actual: 0xFFFF,
            reserved_mask: 0xFF00,
        })
    );
    Ok(())
}

// ============================================================================
// Section F: Decode rejection integration tests (2 functions)
// ============================================================================

/// B-DECODE-001:
/// IpcFrameHeader::decode() returns Err(InvalidCommandFlags) when header
/// is structurally valid but flags are outside the command's valid mask.
/// Example: CompleteAction (zero-mask) with flags=0x0001.
///
/// (InvalidCommandFlags variant), and GAP-5 (decode integration).
#[test]
fn decode_returns_invalid_command_flags_when_complete_action_has_flag_bit_set() -> Result<(), String>
{
    let header_bytes = raw_header_with_flags(IpcCommand::CompleteAction, 0x0001, 0)?;
    let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
    assert_eq!(
        result,
        Err(IpcError::InvalidCommandFlags {
            command: IpcCommand::CompleteAction,
            flags: 0x0001,
        })
    );
    for command in &ZERO_MASK_COMMANDS {
        let header_bytes = raw_header_with_flags(*command, 0x0001, 0)?;
        assert_eq!(
            IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT),
            Err(IpcError::InvalidCommandFlags {
                command: *command,
                flags: 0x0001,
            }),
            "command={:?}",
            command
        );
    }
    Ok(())
}

/// B-DECODE-002:
/// IpcFrameHeader::decode() returns Err(ReservedBitsSet) when header is
/// structurally valid but flags have reserved bits set.
/// Example: Health with flags=0x0100 (bit in reserved high byte).
///
#[test]
fn decode_returns_reserved_bits_set_when_health_has_high_byte_flag_set() -> Result<(), String> {
    let header_bytes = raw_header_with_flags(IpcCommand::Health, 0x0100, 0)?;
    let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
    assert_eq!(
        result,
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::Health,
            actual: 0x0100,
            reserved_mask: 0xFF00,
        })
    );
    for command in &ALL_COMMANDS {
        for &flags in &[0x0100_u16, 0x8000, 0xFF00, 0x1100] {
            let header_bytes = raw_header_with_flags(*command, flags, 0)?;
            assert_eq!(
                IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT),
                Err(IpcError::ReservedBitsSet {
                    command: *command,
                    actual: flags,
                    reserved_mask: 0xFF00,
                }),
                "command={:?} flags={:#06x}",
                command,
                flags
            );
        }
    }
    Ok(())
}

// ============================================================================
// Section G: Decode error precedence tests (3 functions)
// ============================================================================

/// B-DECODE-003:
/// Flag validation errors occur at the correct precedence position in
/// decode: after magic, version, command, reserved field, payload bounds;
/// before returning Ok. When both reserved field is non-zero AND flags
/// are invalid, ReservedNonZero is returned — NOT a flag error.
///
/// This tests the CURRENT decode behavior where reserved field check
/// (step 5) precedes the flag check location (step 8, future).
#[test]
fn decode_returns_reserved_non_zero_not_reserved_bits_set_when_reserved_field_is_nonzero()
-> Result<(), String> {
    // Given: a valid-till-reserved header with reserved_field ≠ 0
    //        and flags that would be rejected if flag check ran first
    let header_bytes = raw_header_bytes(
        IPC_MAGIC,
        IPC_VERSION,
        IpcCommand::Health.as_u16(),
        0x0100, // flags with reserved bit set
        0x0007, // reserved field non-zero
        42,
        0,
    )
    .map_err(err)?;

    // When: decode() is called
    let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);

    // Then: ReservedNonZero is returned, NOT a flag error
    assert_eq!(
        result,
        Err(IpcError::ReservedNonZero { actual: 0x0007 }),
        "ReservedNonZero must take precedence over any flag errors"
    );
    Ok(())
}

/// B-DECODE-004:
/// IpcFrameHeader::decode() preserves UnknownCommand(n) for command
/// IDs 0 and 12..=65535. Downstream dispatch rejects the typed command.
#[test]
fn decode_returns_unknown_command_for_command_ids_0_and_above_11() -> Result<(), String> {
    // Command ID 0
    {
        let header_bytes = raw_header_cmd_id(0, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Ok(IpcFrameHeader::new(IpcCommand::UnknownCommand(0), 0, 0, 0)),
            "command ID 0 must preserve UnknownCommand(0)"
        );
    }

    // Command ID 17 (first above valid range)
    {
        let header_bytes = raw_header_cmd_id(17, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Ok(IpcFrameHeader::new(IpcCommand::UnknownCommand(17), 0, 0, 0)),
            "command ID 17 must preserve UnknownCommand(17)"
        );
    }

    // Command ID 65535 (u16::MAX)
    {
        let header_bytes = raw_header_cmd_id(65535, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Ok(IpcFrameHeader::new(
                IpcCommand::UnknownCommand(65535),
                0,
                0,
                0,
            )),
            "command ID 65535 must preserve UnknownCommand(65535)"
        );
    }

    // Spot-check some intermediate values
    for &cmd_id in &[100_u16, 256, 1000, 16384] {
        let header_bytes = raw_header_cmd_id(cmd_id, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Ok(IpcFrameHeader::new(
                IpcCommand::UnknownCommand(cmd_id),
                0,
                0,
                0,
            )),
            "command ID {} must preserve UnknownCommand({})",
            cmd_id,
            cmd_id
        );
    }
    Ok(())
}

/// B-DECODE-005:
/// The two reserved-related error variants are distinct and come from
/// different wire fields:
///   - ReservedNonZero: reserved field at offset 10..12 is non-zero
///   - ReservedBitsSet: flags field at offset 8..10 has reserved bits
///
/// This test verifies decode() returns ReservedNonZero for the
/// header-level reserved field and ReservedBitsSet for reserved
/// bits in the flags field.
#[test]
fn decode_distinguishes_reserved_non_zero_field_from_reserved_bits_in_flags() -> Result<(), String>
{
    // Test A: reserved field ≠ 0, flags = 0 → ReservedNonZero
    {
        let header_bytes = raw_header_bytes(
            IPC_MAGIC,
            IPC_VERSION,
            IpcCommand::Health.as_u16(),
            0x0000, // flags clean
            0x00FF, // reserved field non-zero
            1,
            0,
        )
        .map_err(err)?;

        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Err(IpcError::ReservedNonZero { actual: 0x00FF }),
            "non-zero reserved field must return ReservedNonZero"
        );
    }

    // Test B: reserved field = 0, flags with reserved bits → ReservedBitsSet
    {
        let header_bytes = raw_header_bytes(
            IPC_MAGIC,
            IPC_VERSION,
            IpcCommand::Health.as_u16(),
            0x0100, // flags with reserved bit (bit 8)
            0x0000, // reserved field clean
            1,
            0,
        )
        .map_err(err)?;

        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        assert_eq!(
            result,
            Err(IpcError::ReservedBitsSet {
                command: IpcCommand::Health,
                actual: 0x0100,
                reserved_mask: 0xFF00,
            })
        );
    }

    // Test C: reserved field = 0, flags = 0 → Ok (control)
    {
        let header_bytes = raw_header_bytes(
            IPC_MAGIC,
            IPC_VERSION,
            IpcCommand::Health.as_u16(),
            0x0000,
            0x0000,
            1,
            0,
        )
        .map_err(err)?;

        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        assert!(result.is_ok(), "clean header must decode successfully");
        let decoded = result.map_err(err)?;
        assert_eq!(decoded.command, IpcCommand::Health);
        assert_eq!(decoded.flags, 0x0000);
    }
    Ok(())
}

// ============================================================================
// Section H: Additional regression and boundary tests
// ============================================================================

/// Verify that decode rejects payload_len = MaxPayloadBytes::DEFAULT + 1
/// (off-by-one at upper bound). Tests that boundary enforcement is strict.
#[test]
fn decode_rejects_payload_len_exceeding_max_bound() -> Result<(), String> {
    let max = DEFAULT_MAX_PAYLOAD;
    let oversized = max.saturating_add(1);

    let header_bytes = raw_header_bytes(
        IPC_MAGIC,
        IPC_VERSION,
        IpcCommand::Health.as_u16(),
        0x0000,
        0x0000,
        1,
        oversized,
    )
    .map_err(err)?;

    let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: usize::try_from(oversized).map_err(err)?,
            limit: usize::try_from(max).map_err(err)?,
        }),
        "decode must reject payload_len={} exceeding max={}",
        oversized,
        max
    );
    Ok(())
}

/// Verify that decode rejects payload_len = MaxPayloadBytes::DEFAULT + 1
/// with a smaller MaxPayloadBytes bound (tight bound test).
#[test]
fn decode_rejects_payload_len_with_tight_max_bound() -> Result<(), String> {
    let tight_max =
        MaxPayloadBytes::new(NonZeroUsize::new(1024).ok_or_else(|| "1024 > 0".to_string())?);
    let oversized: u32 = 1025;

    let header_bytes = raw_header_bytes(
        IPC_MAGIC,
        IPC_VERSION,
        IpcCommand::Health.as_u16(),
        0x0000,
        0x0000,
        1,
        oversized,
    )
    .map_err(err)?;

    let result = IpcFrameHeader::decode(&header_bytes, tight_max);
    assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: 1025,
            limit: 1024,
        }),
        "decode must reject payload_len=1025 exceeding tight max=1024"
    );
    Ok(())
}

/// Verify exact payload_len matches when at max bound but not exceeding.
#[test]
fn decode_accepts_payload_len_exactly_at_tight_max_bound() -> Result<(), String> {
    let tight_max =
        MaxPayloadBytes::new(NonZeroUsize::new(1024).ok_or_else(|| "1024 > 0".to_string())?);

    let header_bytes = raw_header_bytes(
        IPC_MAGIC,
        IPC_VERSION,
        IpcCommand::Health.as_u16(),
        0x0000,
        0x0000,
        1,
        1024,
    )
    .map_err(err)?;

    let result = IpcFrameHeader::decode(&header_bytes, tight_max);
    assert!(
        result.is_ok(),
        "decode must accept payload_len=1024 at tight max=1024"
    );
    let decoded = result.map_err(err)?;
    assert_eq!(decoded.payload_len, 1024);
    Ok(())
}

/// Verify that all 11 commands report their expected wire command ID
/// via as_u16(), and that from_u16() roundtrips correctly for 1..=11.
#[test]
fn all_11_commands_have_correct_wire_ids_and_roundtrip_from_u16() -> Result<(), String> {
    for &command in &ALL_COMMANDS {
        let wire_id = command.as_u16();
        assert!(
            (1..=11).contains(&wire_id),
            "command {:?} has wire ID {} outside 1..=11",
            command,
            wire_id
        );

        let roundtripped = IpcCommand::from_u16(wire_id).map_err(err)?;
        assert_eq!(
            roundtripped, command,
            "from_u16({}) must return {:?}, got {:?}",
            wire_id, command, roundtripped
        );
    }
    Ok(())
}

// ============================================================================
// Section I: Regression reference — existing macro-based roundtrip tests
// ============================================================================
//
// The existing tests at vb_ipc/src/frame/tests.rs use ipc_header_roundtrip_test!
// which passes flags=0xABCD and flags=0xFFFF. After GAP-5 integration, these
// flag values will be rejected.
//
// Test plan §10 documents migration impact:
//   - frame/tests.rs:671 (flags=0xABCD) → replace with command-valid flags
//   - frame/tests.rs:673 (flags=0xFFFF) → replace with command-valid flags
//   - tests.rs:944-954 (flags=0xABCD for SubmitRun) → replace with 0x00FF
//   - tests.rs:1806-1817 (flags=0xABCD for CompleteAction) → replace with 0x0000
//
// This section includes a test that verifies the current behavior (flags=0xABCD
// and 0xFFFF roundtrip) matches the pre-integration state, serving as a
// regression checkpoint.

/// The macro-based roundtrip test values 0xABCD and 0xFFFF carry
/// reserved high-byte bits, so decode rejects them with ReservedBitsSet;
/// only 0x0000 roundtrips.
#[test]
fn regression_existing_roundtrip_macro_flag_values_rejected_at_decode() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let header = IpcFrameHeader::new(*command, 0x0000, 0, 0);
        let encoded = header.encode().map_err(err)?;
        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;
        assert_eq!(decoded.command, *command);
        assert_eq!(decoded.flags, 0x0000);

        for &flags in &[0xABCD_u16, 0xFFFF] {
            let header = IpcFrameHeader::new(*command, flags, 0, 0);
            let encoded = header.encode().map_err(err)?;
            assert_eq!(
                IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
                Err(IpcError::ReservedBitsSet {
                    command: *command,
                    actual: flags,
                    reserved_mask: 0xFF00,
                }),
                "flags={:#06x} must be rejected for {:?}",
                flags,
                command
            );
        }
    }
    Ok(())
}

/// CompleteAction with flags=0xABCD is rejected at decode: 0xABCD
/// carries reserved high-byte bits.
#[test]
fn regression_complete_action_with_flags_0x_abcd_rejected_at_decode() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::CompleteAction, 0xABCD, 0x1234_5678_9ABC_DEF0, 8);
    let encoded = header.encode().map_err(err)?;
    assert_eq!(
        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::CompleteAction,
            actual: 0xABCD,
            reserved_mask: 0xFF00,
        })
    );
    Ok(())
}

/// SubmitRun with flags=0xABCD is rejected at decode: 0xABCD
/// carries reserved high-byte bits.
#[test]
fn regression_submit_run_with_flags_0x_abcd_rejected_at_decode() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::SubmitRun, 0xABCD, 999, 10);
    let encoded = header.encode().map_err(err)?;
    assert_eq!(
        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::SubmitRun,
            actual: 0xABCD,
            reserved_mask: 0xFF00,
        })
    );
    Ok(())
}

// ============================================================================
// Section J: Comprehensive flag test matrix — all 11 commands × flag classes
// ============================================================================

/// Combinatorial test: for each of the 11 commands, test decode
/// across all flag classes defined in the contract matrix (§8.1).
/// Valid classes roundtrip; invalid-low classes return
/// InvalidCommandFlags; reserved classes return ReservedBitsSet.
#[test]
fn flag_matrix_all_11_commands_all_classes_decode_as_expected() -> Result<(), String> {
    /// Represents a flag test case in the contract matrix.
    struct FlagCase {
        label: &'static str,
        flags: u16,
    }

    // Flag classes from §8.1:
    // Valid=0, Valid Low, Valid Max, Invalid Low, Reserved, Reserved+Invalid
    let flag_cases = |cmd: IpcCommand| -> Vec<FlagCase> {
        let mask = CommandFlags::valid_mask(cmd);
        let mut cases = Vec::new();

        // Class: Flags=0 (always valid)
        cases.push(FlagCase {
            label: "zero",
            flags: 0x0000,
        });

        // Class: Valid Low (non-zero valid flag, if mask > 0)
        if mask > 0 {
            cases.push(FlagCase {
                label: "valid_low",
                flags: 0x0001,
            });
        }

        // Class: Valid Max (if mask > 0 and > 1)
        if mask > 1 {
            cases.push(FlagCase {
                label: "valid_max",
                flags: mask,
            });
        }

        // Class: Invalid Low (bit outside mask, no reserved)
        let invalid_low = if mask == 0 {
            Some(0x0001_u16)
        } else if mask == 0x0001 {
            Some(0x0002_u16)
        } else if mask == 0x0003 {
            Some(0x0004_u16)
        } else if mask == 0x0007 {
            Some(0x0008_u16)
        } else {
            // mask == 0x00FF: every low-byte bit is valid, no invalid_low
            None
        };
        if let Some(f) = invalid_low {
            cases.push(FlagCase {
                label: "invalid_low",
                flags: f,
            });
        }

        // Class: Reserved (bit in high byte, low byte clean)
        cases.push(FlagCase {
            label: "reserved",
            flags: 0x0100,
        });
        cases.push(FlagCase {
            label: "reserved_high",
            flags: 0x8000,
        });

        // Class: Reserved + Invalid (bits in both high byte and outside mask)
        let reserved_invalid = if mask == 0 {
            0xFF01_u16
        } else if mask <= 0x0007 {
            // Small mask: use 0xFF00 | (mask + 1)
            0xFF00_u16 | (mask.saturating_add(1) & 0x00FF)
        } else {
            0xFF00_u16 // mask == 0x00FF: all low bits valid, just reserved
        };
        cases.push(FlagCase {
            label: "reserved_plus_invalid",
            flags: reserved_invalid,
        });

        cases
    };

    for command in &ALL_COMMANDS {
        let cases = flag_cases(*command);

        for case in &cases {
            let header = IpcFrameHeader::new(*command, case.flags, 0, 0);
            let encoded = header.encode().map_err(|e| {
                format!(
                    "encode failed for {:?} flags={:#06x} label={}: {:?}",
                    command, case.flags, case.label, e
                )
            })?;

            match case.label {
                "zero" | "valid_low" | "valid_max" => {
                    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT)
                        .map_err(|e| {
                            format!(
                                "decode failed for {:?} flags={:#06x} label={}: {:?}",
                                command, case.flags, case.label, e
                            )
                        })?;
                    assert_eq!(decoded.command, *command);
                    assert_eq!(decoded.flags, case.flags);
                }
                "invalid_low" => {
                    assert_eq!(
                        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
                        Err(IpcError::InvalidCommandFlags {
                            command: *command,
                            flags: case.flags,
                        }),
                        "command={:?} flags={:#06x} label={}",
                        command,
                        case.flags,
                        case.label
                    );
                }
                _ => {
                    assert_eq!(
                        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
                        Err(IpcError::ReservedBitsSet {
                            command: *command,
                            actual: case.flags,
                            reserved_mask: 0xFF00,
                        }),
                        "command={:?} flags={:#06x} label={}",
                        command,
                        case.flags,
                        case.label
                    );
                }
            }
        }
    }
    Ok(())
}
