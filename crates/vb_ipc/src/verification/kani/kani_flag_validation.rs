#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::bounded::MaxPayloadBytes;
use crate::commands::{CommandFlags, IpcCommand};
use crate::error::IpcError;
use crate::frame_types::IpcFrameHeader;

const RESERVED_GLOBAL_MASK: u16 = 0xFF00;

#[derive(Debug, PartialEq, Eq)]
enum FlagCheckResult {
    Valid,
    ReservedBitsSet {
        command: IpcCommand,
        actual: u16,
        reserved_mask: u16,
    },
    InvalidFlags {
        command: IpcCommand,
        flags: u16,
    },
}

impl FlagCheckResult {
    fn is_valid(&self) -> bool {
        matches!(self, FlagCheckResult::Valid)
    }

    fn is_reserved_bits_set(&self) -> bool {
        matches!(self, FlagCheckResult::ReservedBitsSet { .. })
    }

    fn is_invalid_flags(&self) -> bool {
        matches!(self, FlagCheckResult::InvalidFlags { .. })
    }
}

const fn valid_mask_model(command: IpcCommand) -> u16 {
    match command {
        IpcCommand::SubmitRun => 0x00FF,
        IpcCommand::SubmitRunInline => 0x00FF,
        IpcCommand::CancelRun => 0x0000,
        IpcCommand::InspectRun => 0x0003,
        IpcCommand::ListEvents => 0x00FF,
        IpcCommand::AnswerAsk => 0x0000,
        IpcCommand::ListSetAside => 0x0000,
        IpcCommand::CommandOutcome => 0x0000,
        IpcCommand::ListEventsWithStats => 0x0000,
        IpcCommand::InspectPendingAsk => 0x0000,
        IpcCommand::CompleteAction => 0x0000,
        IpcCommand::FailAction => 0x0000,
        IpcCommand::DrainTrace => 0x0007,
        IpcCommand::Health => 0x0000,
        IpcCommand::Shutdown => 0x0000,
        IpcCommand::SubmitBoundGateDecision => 0x0000,
        IpcCommand::UnknownCommand(_) => 0x0000,
    }
}

fn validate_flags_model(command: IpcCommand, raw_flags: u16) -> FlagCheckResult {
    if (raw_flags & RESERVED_GLOBAL_MASK) != 0 {
        return FlagCheckResult::ReservedBitsSet {
            command,
            actual: raw_flags,
            reserved_mask: RESERVED_GLOBAL_MASK,
        };
    }
    let mask = valid_mask_model(command);
    if (raw_flags & !mask) != 0 {
        return FlagCheckResult::InvalidFlags {
            command,
            flags: raw_flags,
        };
    }
    FlagCheckResult::Valid
}

#[derive(Debug, PartialEq, Eq, Copy, Clone)]
enum ValidationOutcome {
    Valid = 0,
    ReservedBitsSet = 1,
    InvalidFlags = 2,
}

fn validate_production_impl(command: IpcCommand, raw_flags: u16) -> ValidationOutcome {
    kani::assert(
        CommandFlags::valid_mask(command) == valid_mask_model(command),
        "production mask equals contract mask",
    );
    match CommandFlags::validate(command, raw_flags) {
        Ok(validated) => {
            kani::assert(
                validated.as_u16() == raw_flags && validated.command() == command,
                "validated command and bits must survive",
            );
            ValidationOutcome::Valid
        }
        Err(IpcError::ReservedBitsSet {
            command: cmd,
            actual,
            reserved_mask,
        }) => {
            kani::assert(
                cmd == command && actual == raw_flags && reserved_mask == RESERVED_GLOBAL_MASK,
                "reserved-bit error fields match input",
            );
            ValidationOutcome::ReservedBitsSet
        }
        Err(IpcError::InvalidCommandFlags {
            command: cmd,
            flags,
        }) => {
            kani::assert(
                cmd == command && flags == raw_flags,
                "invalid-flag error fields match input",
            );
            ValidationOutcome::InvalidFlags
        }
        Err(_) => {
            kani::assert(false, "unexpected flag validation error");
            ValidationOutcome::InvalidFlags
        }
    }
}

fn is_prod_valid(outcome: ValidationOutcome) -> bool {
    matches!(outcome, ValidationOutcome::Valid)
}

fn is_prod_reserved(outcome: ValidationOutcome) -> bool {
    matches!(outcome, ValidationOutcome::ReservedBitsSet)
}

fn is_prod_invalid(outcome: ValidationOutcome) -> bool {
    matches!(outcome, ValidationOutcome::InvalidFlags)
}

const fn is_small_mask_command(command: IpcCommand) -> bool {
    valid_mask_model(command) <= 0x000F
}

const fn is_zero_mask_command(command: IpcCommand) -> bool {
    matches!(
        command,
        IpcCommand::CancelRun
            | IpcCommand::AnswerAsk
            | IpcCommand::CompleteAction
            | IpcCommand::FailAction
            | IpcCommand::Health
            | IpcCommand::Shutdown
            | IpcCommand::SubmitBoundGateDecision
            | IpcCommand::InspectPendingAsk
            | IpcCommand::ListSetAside
            | IpcCommand::CommandOutcome
            | IpcCommand::ListEventsWithStats
            | IpcCommand::UnknownCommand(_)
    )
}

fn assume_known_wire_command(cmd_raw: u16) {
    kani::assume((1..=11).contains(&cmd_raw) || matches!(cmd_raw, 18..=22));
}

#[kani::proof]
fn differential_model_matches_production() {
    let cmd_raw: u16 = kani::any();
    let Ok(command) = IpcCommand::from_u16(cmd_raw) else {
        kani::assert(false, "wire identifiers always have a representation");
        return;
    };
    kani::assert(command.as_u16() == cmd_raw, "wire command roundtrip");
    let expected = match command {
        IpcCommand::SubmitRun => 1,
        IpcCommand::SubmitRunInline => 2,
        IpcCommand::CancelRun => 3,
        IpcCommand::InspectRun => 4,
        IpcCommand::ListEvents => 5,
        IpcCommand::AnswerAsk => 6,
        IpcCommand::CompleteAction => 7,
        IpcCommand::FailAction => 8,
        IpcCommand::DrainTrace => 9,
        IpcCommand::Health => 10,
        IpcCommand::Shutdown => 11,
        IpcCommand::SubmitBoundGateDecision => 18,
        IpcCommand::ListSetAside => 20,
        IpcCommand::CommandOutcome => 21,
        IpcCommand::ListEventsWithStats => 22,
        IpcCommand::InspectPendingAsk => 19,
        IpcCommand::UnknownCommand(tag) => {
            kani::assert(
                !matches!(tag, 1..=11 | 18..=22),
                "known command cannot decode as unknown",
            );
            tag
        }
    };
    kani::assert(
        expected == cmd_raw,
        "wire tags select exactly their declared commands",
    );
    kani::assert(
        (cmd_raw == 18) == (command == IpcCommand::SubmitBoundGateDecision),
        "wire identifier 18 belongs exclusively to SubmitBoundGateDecision",
    );
    kani::cover!(
        command == IpcCommand::SubmitBoundGateDecision,
        "bound decision reachable"
    );
    kani::assert(
        (cmd_raw == 19) == (command == IpcCommand::InspectPendingAsk),
        "wire identifier 19 belongs exclusively to InspectPendingAsk",
    );
    kani::cover!(
        command == IpcCommand::InspectPendingAsk,
        "pending Ask query reachable"
    );
    kani::cover!(
        command == IpcCommand::ListSetAside,
        "ListSetAside reachable"
    );
    kani::cover!(
        command == IpcCommand::CommandOutcome,
        "CommandOutcome reachable"
    );
    kani::cover!(
        command == IpcCommand::ListEventsWithStats,
        "ListEventsWithStats reachable"
    );
    let raw_flags: u16 = kani::any();
    let model_result = validate_flags_model(command, raw_flags);
    let prod_result = validate_production_impl(command, raw_flags);
    kani::assert(
        matches!(
            (&model_result, prod_result),
            (FlagCheckResult::Valid, ValidationOutcome::Valid)
                | (
                    FlagCheckResult::ReservedBitsSet { .. },
                    ValidationOutcome::ReservedBitsSet
                )
                | (
                    FlagCheckResult::InvalidFlags { .. },
                    ValidationOutcome::InvalidFlags
                )
        ),
        "wire flags follow reserved then command precedence",
    );

    kani::cover!(
        is_prod_valid(prod_result),
        "differential: Valid case — model and production agree"
    );
    kani::cover!(
        is_prod_reserved(prod_result),
        "differential: ReservedBitsSet case — model and production agree"
    );
    kani::cover!(
        is_prod_invalid(prod_result),
        "differential: InvalidFlags case — model and production agree"
    );
}

#[kani::proof]
fn differential_zero_mask_consistency() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = IpcCommand::from_u16(cmd_raw);

    match command {
        Ok(cmd) if is_zero_mask_command(cmd) => {
            let raw_flags: u16 = kani::any();

            let model = validate_flags_model(cmd, raw_flags);
            let prod = validate_production_impl(cmd, raw_flags);

            let model_valid = model.is_valid();
            let prod_ok = is_prod_valid(prod);

            kani::cover!(model_valid, "diff-zero: model says Valid");
            kani::cover!(
                !model_valid && model.is_reserved_bits_set(),
                "diff-zero: model says ReservedBitsSet"
            );
            kani::cover!(
                !model_valid && model.is_invalid_flags(),
                "diff-zero: model says InvalidFlags"
            );

            kani::assert(
                model_valid == prod_ok,
                "zero-mask differential: model and production agree on validity",
            );

            if !model_valid {
                if model.is_reserved_bits_set() {
                    kani::assert(
                        is_prod_reserved(prod),
                        "zero-mask differential: ReservedBitsSet ⇔ ReservedBitsSet outcome",
                    );
                } else if model.is_invalid_flags() {
                    kani::assert(
                        is_prod_invalid(prod),
                        "zero-mask differential: InvalidFlags ⇔ InvalidFlags outcome",
                    );
                }
            }
        }
        Ok(_) => {}
        Err(_) => {}
    }
}

#[kani::proof]
fn flag_roundtrip_small_masks() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = IpcCommand::from_u16(cmd_raw);

    match command {
        Ok(cmd) => {
            if !is_small_mask_command(cmd) {
                return;
            }

            let mask = valid_mask_model(cmd);

            let flags: u16 = kani::any();
            kani::assume((flags & !mask) == 0);
            kani::assume((flags & RESERVED_GLOBAL_MASK) == 0);

            let correlation: u64 = kani::any();

            let payload_len: u32 = kani::any();
            kani::assume(
                usize::try_from(payload_len).is_ok_and(|n| n <= MaxPayloadBytes::DEFAULT.get()),
            );

            let header = IpcFrameHeader::new(cmd, flags, correlation, payload_len);

            match header.encode() {
                Ok(bytes) => {
                    kani::cover!(true, "encode succeeded for valid header");

                    let decoded = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT);

                    match decoded {
                        Ok(decoded_header) => {
                            kani::cover!(true, "decode succeeded: roundtrip Ok path");
                            kani::assert(
                                decoded_header.command == cmd,
                                "roundtrip: command preserved",
                            );
                            kani::assert(
                                decoded_header.flags == flags,
                                "roundtrip: flags preserved",
                            );
                            kani::assert(
                                decoded_header.correlation == correlation,
                                "roundtrip: correlation preserved",
                            );
                            kani::assert(
                                decoded_header.payload_len == payload_len,
                                "roundtrip: payload_len preserved",
                            );
                        }
                        Err(_e) => {
                            kani::cover!(
                                true,
                                "decode returned Err for valid-flag header (PRE-INTEGRATION: should not happen)"
                            );
                            kani::assert(
                                false,
                                "decode rejected structurally valid header with model-valid flags",
                            );
                        }
                    }
                }
                Err(_) => {
                    kani::cover!(true, "encode failed (unexpected for in-memory buffer)");
                    kani::assert(false, "encode failed unexpectedly for in-memory header");
                }
            }
        }
        Err(_) => {
            kani::cover!(true, "roundtrip: invalid command ID path (skipped)");
        }
    }
}

#[kani::proof]
fn flag_validate_zero_mask() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = IpcCommand::from_u16(cmd_raw);

    match command {
        Ok(cmd) => {
            if !is_zero_mask_command(cmd) {
                return;
            }

            let raw_flags: u16 = kani::any();

            let model = validate_flags_model(cmd, raw_flags);
            let prod = validate_production_impl(cmd, raw_flags);

            kani::assert(
                model.is_valid() == is_prod_valid(prod),
                "zero-mask: model and production agree on validity classification",
            );

            if raw_flags == 0 {
                kani::cover!(true, "zero_mask: flags=0 path (expected Valid)");
                kani::assert(
                    model.is_valid(),
                    "zero-mask command with flags=0 must validate",
                );
                kani::assert(
                    is_prod_valid(prod),
                    "zero-mask production: flags=0 must be Ok",
                );
            } else if (raw_flags & RESERVED_GLOBAL_MASK) != 0 {
                kani::cover!(true, "zero_mask: reserved bits set path → ReservedBitsSet");
                kani::assert(
                    model.is_reserved_bits_set(),
                    "zero-mask: flags with reserved bits → ReservedBitsSet",
                );
                kani::assert(
                    is_prod_reserved(prod),
                    "zero-mask production: reserved bits → Err(reserved_bits_set)",
                );

                match model {
                    FlagCheckResult::ReservedBitsSet {
                        command: err_cmd,
                        actual: err_actual,
                        reserved_mask: err_mask,
                    } => {
                        kani::assert(err_cmd == cmd, "ReservedBitsSet: command field matches");
                        kani::assert(
                            err_actual == raw_flags,
                            "ReservedBitsSet: actual field matches",
                        );
                        kani::assert(
                            err_mask == RESERVED_GLOBAL_MASK,
                            "ReservedBitsSet: reserved_mask == 0xFF00",
                        );
                    }
                    _ => {}
                }
            } else {
                kani::cover!(
                    true,
                    "zero_mask: flags≠0, low-byte only path → InvalidFlags"
                );
                kani::assert(
                    model.is_invalid_flags(),
                    "zero-mask: low-byte-only non-zero flags → InvalidFlags",
                );
                kani::assert(
                    is_prod_invalid(prod),
                    "zero-mask production: invalid low-byte → Err(invalid_flags)",
                );

                match model {
                    FlagCheckResult::InvalidFlags {
                        command: err_cmd,
                        flags: err_flags,
                    } => {
                        kani::assert(err_cmd == cmd, "InvalidFlags: command field matches");
                        kani::assert(err_flags == raw_flags, "InvalidFlags: flags field matches");
                    }
                    _ => {}
                }
            }
        }
        Err(_) => {
            kani::cover!(true, "zero_mask: invalid command ID path (skipped)");
        }
    }
}

#[kani::proof]
fn flag_validate_small_mask() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = IpcCommand::from_u16(cmd_raw);

    match command {
        Ok(cmd) => {
            if !is_small_mask_command(cmd) {
                return;
            }

            let mask = valid_mask_model(cmd);
            let raw_flags: u16 = kani::any();

            let model = validate_flags_model(cmd, raw_flags);
            let prod = validate_production_impl(cmd, raw_flags);

            kani::assert(
                model.is_valid() == is_prod_valid(prod),
                "small-mask: model and production agree on validity",
            );

            let has_reserved = (raw_flags & RESERVED_GLOBAL_MASK) != 0;
            let has_invalid = (raw_flags & !mask) != 0;

            if has_reserved {
                kani::cover!(true, "small_mask: reserved bits set path → ReservedBitsSet");
                kani::assert(
                    model.is_reserved_bits_set(),
                    "small-mask: reserved bits → ReservedBitsSet",
                );
                kani::assert(
                    is_prod_reserved(prod),
                    "small-mask production: reserved → Err(reserved_bits_set)",
                );

                match model {
                    FlagCheckResult::ReservedBitsSet {
                        command: err_cmd,
                        actual: err_actual,
                        reserved_mask: err_mask,
                    } => {
                        kani::assert(err_cmd == cmd, "ReservedBitsSet command matches");
                        kani::assert(err_actual == raw_flags, "ReservedBitsSet actual matches");
                        kani::assert(
                            err_mask == RESERVED_GLOBAL_MASK,
                            "ReservedBitsSet reserved_mask == 0xFF00",
                        );
                    }
                    _ => {}
                }
            } else if has_invalid {
                kani::cover!(true, "small_mask: invalid flags path → InvalidFlags");
                kani::assert(
                    model.is_invalid_flags(),
                    "small-mask: invalid bits → InvalidFlags",
                );
                kani::assert(
                    is_prod_invalid(prod),
                    "small-mask production: invalid → Err(invalid_flags)",
                );

                match model {
                    FlagCheckResult::InvalidFlags {
                        command: err_cmd,
                        flags: err_flags,
                    } => {
                        kani::assert(err_cmd == cmd, "InvalidFlags command matches");
                        kani::assert(err_flags == raw_flags, "InvalidFlags flags matches");
                    }
                    _ => {}
                }
            } else {
                kani::cover!(true, "small_mask: valid flags path → Valid");
                kani::assert(model.is_valid(), "small-mask: valid flags → Valid");
                kani::assert(is_prod_valid(prod), "small-mask production: valid → Ok");
            }
        }
        Err(_) => {
            kani::cover!(true, "small_mask: invalid command ID path (skipped)");
        }
    }
}

#[kani::proof]
fn reserved_bits_all_commands() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = IpcCommand::from_u16(cmd_raw);

    match command {
        Ok(cmd) => {
            let high_byte: u8 = kani::any();
            kani::assume(high_byte > 0);

            let low_byte: u8 = kani::any();

            let raw_flags = u16::from_be_bytes([high_byte, low_byte]);

            let model = validate_flags_model(cmd, raw_flags);
            let prod = validate_production_impl(cmd, raw_flags);

            kani::assert(
                model.is_reserved_bits_set(),
                "any reserved bit → ReservedBitsSet",
            );
            kani::assert(
                is_prod_reserved(prod),
                "production: reserved bits → Err(reserved_bits_set)",
            );

            kani::cover!(true, "reserved_bits: ReservedBitsSet path reached");

            match model {
                FlagCheckResult::ReservedBitsSet {
                    command: err_cmd,
                    actual: err_actual,
                    reserved_mask: err_mask,
                } => {
                    kani::assert(
                        err_cmd == cmd,
                        "ReservedBitsSet.command matches input command",
                    );
                    kani::assert(
                        err_actual == raw_flags,
                        "ReservedBitsSet.actual matches raw flags",
                    );
                    kani::assert(
                        err_mask == RESERVED_GLOBAL_MASK,
                        "ReservedBitsSet.reserved_mask == 0xFF00",
                    );
                }
                FlagCheckResult::InvalidFlags { .. } => {
                    kani::cover!(
                        false,
                        "reserved_bits: InvalidFlags path (SHOULD NOT BE REACHED — precedence violation)"
                    );
                    kani::assert(
                        false,
                        "ReservedBitsSet must be returned, not InvalidFlags, when reserved bits are set",
                    );
                }
                FlagCheckResult::Valid => {
                    kani::cover!(
                        false,
                        "reserved_bits: Valid path (SHOULD NOT BE REACHED — reserved bits accepted)"
                    );
                    kani::assert(false, "flags with reserved bits must never be Valid");
                }
            }
        }
        Err(_) => {
            kani::cover!(true, "reserved_bits: invalid command ID path (skipped)");
        }
    }
}

#[path = "kani_flag_validation/decode_integration.rs"]
mod decode_integration;
