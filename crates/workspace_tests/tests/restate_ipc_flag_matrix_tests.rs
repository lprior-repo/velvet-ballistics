#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::num::NonZeroUsize;
#[allow(unused_imports)]
use vb_core::DiagnosticCode;
use vb_ipc::{
    CommandFlags, IPC_HEADER_LEN, IPC_MAGIC, IPC_VERSION, IpcCommand, IpcError, IpcFrameHeader,
    MaxPayloadBytes,
};

const DEFAULT_MAX_PAYLOAD: u32 = 1_048_576;

const ALL_COMMANDS: [IpcCommand; 13] = [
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
    IpcCommand::SubmitBoundGateDecision,
    IpcCommand::InspectPendingAsk,
];

const ZERO_MASK_COMMANDS: [IpcCommand; 8] = [
    IpcCommand::CancelRun,
    IpcCommand::AnswerAsk,
    IpcCommand::CompleteAction,
    IpcCommand::FailAction,
    IpcCommand::Health,
    IpcCommand::Shutdown,
    IpcCommand::SubmitBoundGateDecision,
    IpcCommand::InspectPendingAsk,
];

const NONZERO_MASK_COMMANDS: [IpcCommand; 5] = [
    IpcCommand::SubmitRun,
    IpcCommand::SubmitRunInline,
    IpcCommand::InspectRun,
    IpcCommand::ListEvents,
    IpcCommand::DrainTrace,
];

const CONTRACT_VALID_MASKS: [(IpcCommand, u16); 13] = [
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
    (IpcCommand::SubmitBoundGateDecision, 0x0000),
    (IpcCommand::InspectPendingAsk, 0x0000),
];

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

fn raw_header_cmd_id(command_id: u16, flags: u16) -> Result<[u8; IPC_HEADER_LEN], String> {
    raw_header_bytes(IPC_MAGIC, IPC_VERSION, command_id, flags, 0, 0, 0).map_err(err)
}

#[cfg(not(kani))]
#[test]
fn proptest_header_roundtrip_preserves_all_fields() -> Result<(), String> {
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let mut rng = StdRng::seed_from_u64(0xDEAD_BEEF_CAFE_BABE);

    for _ in 0..1000 {
        let cmd_idx: usize = rng.random_range(0..ALL_COMMANDS.len());
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;

        let flags: u16 = rng.random_range(0..=CommandFlags::valid_mask(command));

        let correlation: u64 = rng.random();

        let payload_len: u32 = rng.random_range(0..=(DEFAULT_MAX_PAYLOAD));

        let header = IpcFrameHeader::new(command, flags, correlation, payload_len);
        let encoded = header.encode().map_err(err)?;

        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

        try_assert_eq!(
            decoded.command,
            command,
            "command mismatch: {:?} vs {:?} for flags={:#06x} corr={} plen={}",
            decoded.command,
            command,
            flags,
            correlation,
            payload_len
        )?;
        try_assert_eq!(
            decoded.flags,
            flags,
            "flags mismatch: {:#06x} vs {:#06x} for command {:?}",
            decoded.flags,
            flags,
            command
        )?;
        try_assert_eq!(
            decoded.correlation,
            correlation,
            "correlation mismatch: {} vs {} for command {:?}",
            decoded.correlation,
            correlation,
            command
        )?;
        try_assert_eq!(
            decoded.payload_len,
            payload_len,
            "payload_len mismatch: {} vs {} for command {:?}",
            decoded.payload_len,
            payload_len,
            command
        )?;
    }
    Ok(())
}

#[test]
fn proptest_decode_rejects_invalid_flags_per_command() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        for &test_flag in &[0x0000_u16, 0x0001, 0x00FF, 0x0100, 0xFF00, 0xFF01, 0xFFFF] {
            let header_bytes = raw_header_with_flags(*command, test_flag, 0)?;
            let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
            if (test_flag & CommandFlags::reserved_global_mask()) != 0 {
                try_assert_eq!(
                    result,
                    Err(IpcError::ReservedBitsSet {
                        command: *command,
                        actual: test_flag,
                        reserved_mask: CommandFlags::reserved_global_mask(),
                    }),
                    "command={:?} flags={:#06x}",
                    command,
                    test_flag
                )?;
            } else if (test_flag & !CommandFlags::valid_mask(*command)) != 0 {
                try_assert_eq!(
                    result,
                    Err(IpcError::InvalidCommandFlags {
                        command: *command,
                        flags: test_flag,
                    }),
                    "command={:?} flags={:#06x}",
                    command,
                    test_flag
                )?;
            } else {
                let decoded = result.map_err(err)?;
                try_assert_eq!(decoded.command, *command)?;
                try_assert_eq!(decoded.flags, test_flag)?;
            }
        }
    }
    Ok(())
}

#[test]
fn proptest_idempotent_header_encode_decode_roundtrip() -> Result<(), String> {
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let mut rng = StdRng::seed_from_u64(0xCAFE_FADE_FEED_FACE);

    for _ in 0..500 {
        let cmd_idx: usize = rng.random_range(0..ALL_COMMANDS.len());
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;
        let flags: u16 = rng.random_range(0..=CommandFlags::valid_mask(command));
        let correlation: u64 = rng.random();
        let payload_len: u32 = rng.random_range(0..=(DEFAULT_MAX_PAYLOAD));

        let header = IpcFrameHeader::new(command, flags, correlation, payload_len);

        let encoded1 = header.encode().map_err(err)?;
        let decoded1 = IpcFrameHeader::decode(&encoded1, MaxPayloadBytes::DEFAULT).map_err(err)?;

        let encoded2 = decoded1.encode().map_err(err)?;
        let decoded2 = IpcFrameHeader::decode(&encoded2, MaxPayloadBytes::DEFAULT).map_err(err)?;

        try_assert_eq!(
            decoded1,
            decoded2,
            "idempotent roundtrip failed: first decode {:?} != second decode {:?}",
            decoded1,
            decoded2
        )?;
    }
    Ok(())
}

#[test]
fn proptest_encode_succeeds_for_any_flags_value() -> Result<(), String> {
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let mut rng = StdRng::seed_from_u64(0xFEED_FACE_CAFE_BABE);

    for _ in 0..500 {
        let cmd_idx: usize = rng.random_range(0..ALL_COMMANDS.len());
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;
        let flags: u16 = rng.random();
        let correlation: u64 = rng.random();
        let payload_len: u32 = rng.random_range(0..=(DEFAULT_MAX_PAYLOAD));

        let header = IpcFrameHeader::new(command, flags, correlation, payload_len);

        let encoded = header.encode();
        ensure!(
            encoded.is_ok(),
            "encode must succeed for any flags value: command={:?} flags={:#06x}",
            command,
            flags
        )?;

        let bytes = encoded.map_err(err)?;

        let encoded_flags = u16::from_le_bytes([bytes[8], bytes[9]]);
        try_assert_eq!(
            encoded_flags,
            flags,
            "encoded flags at offset 8..10 must match input: expected {:#06x}, got {:#06x}",
            flags,
            encoded_flags
        )?;
    }
    Ok(())
}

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

#[test]
fn proptest_decode_reserved_field_error_takes_precedence_over_flag_error() -> Result<(), String> {
    use rand::Rng;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    let mut rng = StdRng::seed_from_u64(0xBEEF_DEAD_FADE_CAFE);

    for _ in 0..200 {
        let cmd_idx: usize = rng.random_range(0..ALL_COMMANDS.len());
        let command = *ALL_COMMANDS
            .get(cmd_idx)
            .ok_or_else(|| format!("cmd_idx {cmd_idx} out of bounds"))?;

        let flags: u16 = loop {
            let f: u16 = rng.random();
            if (f & CommandFlags::reserved_global_mask()) != 0
                || (f & !CommandFlags::valid_mask(command)) != 0
            {
                break f;
            }
        };

        let reserved: u16 = loop {
            let r: u16 = rng.random();
            if r != 0 {
                break r;
            }
        };

        let header_bytes = raw_header_with_flags(command, flags, reserved)?;

        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);

        try_assert_eq!(
            result,
            Err(IpcError::ReservedNonZero { actual: reserved }),
            "ReservedNonZero must take precedence over flag errors: command={:?} flags={:#06x} reserved={:#06x}",
            command,
            flags,
            reserved
        )?;
    }
    Ok(())
}

#[test]
fn validate_zero_flags_succeeds_for_all_11_commands() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let result = CommandFlags::validate(*command, 0x0000);
        ensure!(
            result.is_ok(),
            "zero flags should be valid for {:?}",
            command
        )?;
        try_assert_eq!(result.map_err(err)?.as_u16(), 0)?;
    }
    Ok(())
}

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
            try_assert_eq!(
                f & !mask,
                0,
                "test flag {:#06x} must be within mask {:#06x} for {:?} (setup)",
                f,
                mask,
                command
            )?;
            let result = CommandFlags::validate(*command, f);
            ensure!(
                result.is_ok(),
                "flags {:#06x} should be valid for {:?}",
                f,
                command
            )?;
            try_assert_eq!(result.map_err(err)?.as_u16(), f)?;
        }
    }
    try_assert_eq!(
        CommandFlags::validate(IpcCommand::SubmitRun, 0x0001)
            .map_err(err)?
            .as_u16(),
        0x0001
    )?;
    try_assert_eq!(
        CommandFlags::validate(IpcCommand::InspectRun, 0x0001)
            .map_err(err)?
            .as_u16(),
        0x0001
    )?;
    try_assert_eq!(
        CommandFlags::validate(IpcCommand::DrainTrace, 0x0004)
            .map_err(err)?
            .as_u16(),
        0x0004
    )?;
    Ok(())
}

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

#[test]
fn command_flags_as_u16_returns_the_validated_value() -> Result<(), String> {
    let flags = CommandFlags::validate(IpcCommand::SubmitRunInline, 0x00FF).map_err(err)?;
    try_assert_eq!(flags.as_u16(), 0x00FF)?;
    let flags = CommandFlags::validate(IpcCommand::Health, 0).map_err(err)?;
    try_assert_eq!(flags.as_u16(), 0)?;
    Ok(())
}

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

#[test]
fn health_command_header_with_zero_payload_roundtrips() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0x0000, 42, 0);

    let encoded = header.encode().map_err(err)?;
    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

    try_assert_eq!(decoded.command, IpcCommand::Health)?;
    try_assert_eq!(decoded.flags, 0x0000)?;
    try_assert_eq!(decoded.correlation, 42)?;
    try_assert_eq!(decoded.payload_len, 0)?;
    Ok(())
}

#[test]
fn submit_run_inline_command_header_with_payload_len_at_bound_roundtrips() -> Result<(), String> {
    let max_payload = DEFAULT_MAX_PAYLOAD;
    let header = IpcFrameHeader::new(IpcCommand::SubmitRunInline, 0x00FF, u64::MAX, max_payload);

    let encoded = header.encode().map_err(err)?;
    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

    try_assert_eq!(decoded.command, IpcCommand::SubmitRunInline)?;
    try_assert_eq!(decoded.flags, 0x00FF)?;
    try_assert_eq!(decoded.correlation, u64::MAX)?;
    try_assert_eq!(decoded.payload_len, max_payload)?;
    Ok(())
}

#[test]
fn all_11_ipc_commands_roundtrip_header_with_valid_flags() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let flags: u16 = if mask > 0 { mask } else { 0x0000 };
        let correlation = u64::from(command.as_u16());

        let header = IpcFrameHeader::new(*command, flags, correlation, 0);

        let encoded = header.encode().map_err(err)?;
        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

        try_assert_eq!(
            decoded.command,
            *command,
            "command mismatch for {:?} with flags={:#06x}",
            command,
            flags
        )?;
        try_assert_eq!(
            decoded.flags,
            flags,
            "flags mismatch for {:?}: expected {:#06x}, got {:#06x}",
            command,
            flags,
            decoded.flags
        )?;
        try_assert_eq!(
            decoded.correlation,
            correlation,
            "correlation mismatch for {:?}",
            command
        )?;
        try_assert_eq!(
            decoded.payload_len,
            0,
            "payload_len mismatch for {:?}",
            command
        )?;
    }
    Ok(())
}

#[test]
fn header_flag_bits_roundtrip_at_zero_min_and_max_for_each_command() -> Result<(), String> {
    for command in &NONZERO_MASK_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let test_flags: Vec<u16> = {
            let mut v = vec![0x0000_u16];
            if mask > 0 {
                v.push(0x0001_u16);
                v.push(mask);
            }
            v
        };

        for &flags in &test_flags {
            let header = IpcFrameHeader::new(*command, flags, 0, 0);
            let encoded = header.encode().map_err(err)?;
            let decoded =
                IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

            try_assert_eq!(
                decoded.flags,
                flags,
                "flag bit identity lost for {:?}: expected {:#06x}, got {:#06x}",
                command,
                flags,
                decoded.flags
            )?;
            try_assert_eq!(
                decoded.command,
                *command,
                "command mismatch for {:?} with flags={:#06x}",
                command,
                flags
            )?;
        }
    }
    Ok(())
}

#[test]
fn encode_accepts_all_flags_bits_even_those_rejected_at_decode() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0xFFFF, 0, 0);

    let encoded = header.encode();

    ensure!(
        encoded.is_ok(),
        "encode must succeed even with flags=0xFFFF"
    )?;

    let bytes = encoded.map_err(err)?;

    try_assert_eq!(
        bytes.len(),
        IPC_HEADER_LEN,
        "encoded header must be 24 bytes"
    )?;
    let actual_flags = u16::from_le_bytes([bytes[8], bytes[9]]);
    try_assert_eq!(
        actual_flags,
        0xFFFF,
        "encoded flags at offset 8..10 must be 0xFFFF LE, got {:#06x}",
        actual_flags
    )?;
    Ok(())
}

#[test]
fn decode_accepts_payload_len_zero_for_commands_that_allow_it() -> Result<(), String> {
    let test_commands = [IpcCommand::Health, IpcCommand::Shutdown];

    for &command in &test_commands {
        let header = IpcFrameHeader::new(command, 0x0000, 1, 0);
        let encoded = header.encode().map_err(err)?;
        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;

        try_assert_eq!(
            decoded.command,
            command,
            "command mismatch for {:?}",
            command
        )?;
        try_assert_eq!(
            decoded.payload_len,
            0,
            "payload_len must be 0 for {:?}",
            command
        )?;
        try_assert_eq!(
            decoded.flags,
            0x0000,
            "flags must be 0x0000 for {:?}",
            command
        )?;
    }
    Ok(())
}

#[test]
fn decode_accepts_payload_len_equal_to_max_bound() -> Result<(), String> {
    let max_payload = DEFAULT_MAX_PAYLOAD;

    let header = IpcFrameHeader::new(IpcCommand::SubmitRunInline, 0x0000, 1, max_payload);

    let encoded = header.encode().map_err(err)?;

    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);

    ensure!(
        decoded.is_ok(),
        "decode must succeed for payload_len={} (MaxPayloadBytes::DEFAULT)",
        max_payload
    )?;
    let decoded = decoded.map_err(err)?;
    try_assert_eq!(
        decoded.payload_len,
        max_payload,
        "payload_len must equal max bound: expected {}, got {}",
        max_payload,
        decoded.payload_len
    )?;
    try_assert_eq!(decoded.command, IpcCommand::SubmitRunInline)?;
    Ok(())
}

#[test]
fn header_encode_decode_is_idempotent_for_valid_headers() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let mask = CommandFlags::valid_mask(*command);
        let flags: u16 = if mask > 0 { mask } else { 0x0000 };
        let correlation = u64::from(command.as_u16()).saturating_mul(7);

        let header = IpcFrameHeader::new(*command, flags, correlation, 0);

        let enc1 = header.encode().map_err(err)?;
        let dec1 = IpcFrameHeader::decode(&enc1, MaxPayloadBytes::DEFAULT).map_err(err)?;

        let enc2 = dec1.encode().map_err(err)?;
        let dec2 = IpcFrameHeader::decode(&enc2, MaxPayloadBytes::DEFAULT).map_err(err)?;

        try_assert_eq!(
            dec1,
            dec2,
            "idempotent roundtrip failed for {:?}: first={:?}, second={:?}",
            command,
            dec1,
            dec2
        )?;
    }
    Ok(())
}

#[test]
fn header_decode_rejects_flags_ffff_with_reserved_bits_set() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0xFFFF, 99, 0);
    let encoded = header.encode().map_err(err)?;
    try_assert_eq!(
        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::Health,
            actual: 0xFFFF,
            reserved_mask: 0xFF00,
        })
    )?;
    Ok(())
}

#[test]
fn decode_returns_invalid_command_flags_when_complete_action_has_flag_bit_set() -> Result<(), String>
{
    let header_bytes = raw_header_with_flags(IpcCommand::CompleteAction, 0x0001, 0)?;
    let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
    try_assert_eq!(
        result,
        Err(IpcError::InvalidCommandFlags {
            command: IpcCommand::CompleteAction,
            flags: 0x0001,
        })
    )?;
    for command in &ZERO_MASK_COMMANDS {
        let header_bytes = raw_header_with_flags(*command, 0x0001, 0)?;
        try_assert_eq!(
            IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT),
            Err(IpcError::InvalidCommandFlags {
                command: *command,
                flags: 0x0001,
            }),
            "command={:?}",
            command
        )?;
    }
    Ok(())
}

#[test]
fn decode_returns_reserved_bits_set_when_health_has_high_byte_flag_set() -> Result<(), String> {
    let header_bytes = raw_header_with_flags(IpcCommand::Health, 0x0100, 0)?;
    let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
    try_assert_eq!(
        result,
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::Health,
            actual: 0x0100,
            reserved_mask: 0xFF00,
        })
    )?;
    for command in &ALL_COMMANDS {
        for &flags in &[0x0100_u16, 0x8000, 0xFF00, 0x1100] {
            let header_bytes = raw_header_with_flags(*command, flags, 0)?;
            try_assert_eq!(
                IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT),
                Err(IpcError::ReservedBitsSet {
                    command: *command,
                    actual: flags,
                    reserved_mask: 0xFF00,
                }),
                "command={:?} flags={:#06x}",
                command,
                flags
            )?;
        }
    }
    Ok(())
}

#[test]
fn decode_returns_reserved_non_zero_not_reserved_bits_set_when_reserved_field_is_nonzero()
-> Result<(), String> {
    let header_bytes = raw_header_bytes(
        IPC_MAGIC,
        IPC_VERSION,
        IpcCommand::Health.as_u16(),
        0x0100,
        0x0007,
        42,
        0,
    )
    .map_err(err)?;

    let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);

    try_assert_eq!(
        result,
        Err(IpcError::ReservedNonZero { actual: 0x0007 }),
        "ReservedNonZero must take precedence over any flag errors"
    )?;
    Ok(())
}

#[test]
fn decode_returns_unknown_command_for_command_ids_0_and_above_11() -> Result<(), String> {
    {
        let header_bytes = raw_header_cmd_id(0, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        try_assert_eq!(
            result,
            Ok(IpcFrameHeader::new(IpcCommand::UnknownCommand(0), 0, 0, 0)),
            "command ID 0 must preserve UnknownCommand(0)"
        )?;
    }

    {
        let header_bytes = raw_header_cmd_id(17, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        try_assert_eq!(
            result,
            Ok(IpcFrameHeader::new(IpcCommand::UnknownCommand(17), 0, 0, 0)),
            "command ID 17 must preserve UnknownCommand(17)"
        )?;
    }

    {
        let header_bytes = raw_header_cmd_id(65535, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        try_assert_eq!(
            result,
            Ok(IpcFrameHeader::new(
                IpcCommand::UnknownCommand(65535),
                0,
                0,
                0,
            )),
            "command ID 65535 must preserve UnknownCommand(65535)"
        )?;
    }

    for &cmd_id in &[100_u16, 256, 1000, 16384] {
        let header_bytes = raw_header_cmd_id(cmd_id, 0x0000)?;
        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        try_assert_eq!(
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
        )?;
    }
    Ok(())
}

#[test]
fn decode_distinguishes_reserved_non_zero_field_from_reserved_bits_in_flags() -> Result<(), String>
{
    {
        let header_bytes = raw_header_bytes(
            IPC_MAGIC,
            IPC_VERSION,
            IpcCommand::Health.as_u16(),
            0x0000,
            0x00FF,
            1,
            0,
        )
        .map_err(err)?;

        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        try_assert_eq!(
            result,
            Err(IpcError::ReservedNonZero { actual: 0x00FF }),
            "non-zero reserved field must return ReservedNonZero"
        )?;
    }

    {
        let header_bytes = raw_header_bytes(
            IPC_MAGIC,
            IPC_VERSION,
            IpcCommand::Health.as_u16(),
            0x0100,
            0x0000,
            1,
            0,
        )
        .map_err(err)?;

        let result = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT);
        try_assert_eq!(
            result,
            Err(IpcError::ReservedBitsSet {
                command: IpcCommand::Health,
                actual: 0x0100,
                reserved_mask: 0xFF00,
            })
        )?;
    }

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
        ensure!(result.is_ok(), "clean header must decode successfully")?;
        let decoded = result.map_err(err)?;
        try_assert_eq!(decoded.command, IpcCommand::Health)?;
        try_assert_eq!(decoded.flags, 0x0000)?;
    }
    Ok(())
}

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
    try_assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: usize::try_from(oversized).map_err(err)?,
            limit: usize::try_from(max).map_err(err)?,
        }),
        "decode must reject payload_len={} exceeding max={}",
        oversized,
        max
    )?;
    Ok(())
}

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
    try_assert_eq!(
        result,
        Err(IpcError::PayloadTooLarge {
            actual: 1025,
            limit: 1024,
        }),
        "decode must reject payload_len=1025 exceeding tight max=1024"
    )?;
    Ok(())
}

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
    ensure!(
        result.is_ok(),
        "decode must accept payload_len=1024 at tight max=1024"
    )?;
    let decoded = result.map_err(err)?;
    try_assert_eq!(decoded.payload_len, 1024)?;
    Ok(())
}

#[test]
fn known_commands_have_correct_wire_ids_and_roundtrip_from_u16() -> Result<(), String> {
    let wire_ids = (1..=11).chain([18, 19]);
    for (command, wire_id) in ALL_COMMANDS.into_iter().zip(wire_ids) {
        try_assert_eq!(command.as_u16(), wire_id)?;

        let roundtripped = IpcCommand::from_u16(wire_id).map_err(err)?;
        try_assert_eq!(
            roundtripped,
            command,
            "from_u16({}) must return {:?}, got {:?}",
            wire_id,
            command,
            roundtripped
        )?;
    }
    Ok(())
}

#[test]
fn regression_existing_roundtrip_macro_flag_values_rejected_at_decode() -> Result<(), String> {
    for command in &ALL_COMMANDS {
        let header = IpcFrameHeader::new(*command, 0x0000, 0, 0);
        let encoded = header.encode().map_err(err)?;
        let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT).map_err(err)?;
        try_assert_eq!(decoded.command, *command)?;
        try_assert_eq!(decoded.flags, 0x0000)?;

        for &flags in &[0xABCD_u16, 0xFFFF] {
            let header = IpcFrameHeader::new(*command, flags, 0, 0);
            let encoded = header.encode().map_err(err)?;
            try_assert_eq!(
                IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
                Err(IpcError::ReservedBitsSet {
                    command: *command,
                    actual: flags,
                    reserved_mask: 0xFF00,
                }),
                "flags={:#06x} must be rejected for {:?}",
                flags,
                command
            )?;
        }
    }
    Ok(())
}

#[test]
fn regression_complete_action_with_flags_0x_abcd_rejected_at_decode() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::CompleteAction, 0xABCD, 0x1234_5678_9ABC_DEF0, 8);
    let encoded = header.encode().map_err(err)?;
    try_assert_eq!(
        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::CompleteAction,
            actual: 0xABCD,
            reserved_mask: 0xFF00,
        })
    )?;
    Ok(())
}

#[test]
fn regression_submit_run_with_flags_0x_abcd_rejected_at_decode() -> Result<(), String> {
    let header = IpcFrameHeader::new(IpcCommand::SubmitRun, 0xABCD, 999, 10);
    let encoded = header.encode().map_err(err)?;
    try_assert_eq!(
        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
        Err(IpcError::ReservedBitsSet {
            command: IpcCommand::SubmitRun,
            actual: 0xABCD,
            reserved_mask: 0xFF00,
        })
    )?;
    Ok(())
}

#[test]
fn flag_matrix_all_11_commands_all_classes_decode_as_expected() -> Result<(), String> {
    struct FlagCase {
        label: &'static str,
        flags: u16,
    }

    let flag_cases = |cmd: IpcCommand| -> Vec<FlagCase> {
        let mask = CommandFlags::valid_mask(cmd);
        let mut cases = Vec::new();

        cases.push(FlagCase {
            label: "zero",
            flags: 0x0000,
        });

        if mask > 0 {
            cases.push(FlagCase {
                label: "valid_low",
                flags: 0x0001,
            });
        }

        if mask > 1 {
            cases.push(FlagCase {
                label: "valid_max",
                flags: mask,
            });
        }

        let invalid_low = if mask == 0 {
            Some(0x0001_u16)
        } else if mask == 0x0001 {
            Some(0x0002_u16)
        } else if mask == 0x0003 {
            Some(0x0004_u16)
        } else if mask == 0x0007 {
            Some(0x0008_u16)
        } else {
            None
        };
        if let Some(f) = invalid_low {
            cases.push(FlagCase {
                label: "invalid_low",
                flags: f,
            });
        }

        cases.push(FlagCase {
            label: "reserved",
            flags: 0x0100,
        });
        cases.push(FlagCase {
            label: "reserved_high",
            flags: 0x8000,
        });

        let reserved_invalid = if mask == 0 {
            0xFF01_u16
        } else if mask <= 0x0007 {
            0xFF00_u16 | (mask.saturating_add(1) & 0x00FF)
        } else {
            0xFF00_u16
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
                    try_assert_eq!(decoded.command, *command)?;
                    try_assert_eq!(decoded.flags, case.flags)?;
                }
                "invalid_low" => {
                    try_assert_eq!(
                        IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT),
                        Err(IpcError::InvalidCommandFlags {
                            command: *command,
                            flags: case.flags,
                        }),
                        "command={:?} flags={:#06x} label={}",
                        command,
                        case.flags,
                        case.label
                    )?;
                }
                _ => {
                    try_assert_eq!(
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
                    )?;
                }
            }
        }
    }
    Ok(())
}
