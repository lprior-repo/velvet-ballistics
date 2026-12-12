//! Kani harnesses for the `SubmitBoundGateDecision` (wire ID 18) flag-mask
//! contract and for the independent differential of the contract model
//! against the REAL production `CommandFlags` API.
//!
//! vb-vbdhm: every production command must have an independently verified
//! Kani mask. The parent module's differential harnesses compare the
//! contract model against a re-implementation of the production logic;
//! these harnesses compare the same model against the real production
//! `CommandFlags` API (`valid_mask`, `validate`, and the error fields) and
//! give `SubmitBoundGateDecision` focused coverage that the pre-extension
//! `1..=11` command domain never exercised.
//!
//! Contract references: §2.1 (reserved global mask 0xFF00, validation
//! order), §2.2 (per-command valid masks), §2.4 (model outcomes), INV-6
//! (`valid_mask(C) & 0xFF00 == 0`), TB-VB39JP-001, PO-VB39JP-016.

use super::*;

use crate::commands::CommandFlags;
use crate::error::IpcError;

// ============================================================================
// vb-vbdhm: SubmitBoundGateDecision wire identifier roundtrip
// ============================================================================

/// `SubmitBoundGateDecision` keeps its dedicated wire ID: 18 encodes to 18
/// and 18 parses back to the same variant, without colliding with the 11
/// canonical command IDs (Contract §2.2).
#[kani::proof]
fn submit_bound_gate_decision_wire_id_roundtrip() {
    let command = IpcCommand::SubmitBoundGateDecision;

    kani::assert(
        command.as_u16() == 18,
        "sbgd: SubmitBoundGateDecision wire ID is 18",
    );
    kani::cover!(true, "sbgd: wire roundtrip exercised");
    kani::assert(
        IpcCommand::from_u16(command.as_u16()) == Ok(command),
        "sbgd: wire ID 18 parses back to SubmitBoundGateDecision",
    );
    kani::assert(
        IpcCommand::from_u16(11) != Ok(command),
        "sbgd: canonical ID 11 does not parse to SubmitBoundGateDecision",
    );
}

// ============================================================================
// vb-vbdhm: SubmitBoundGateDecision mask model ⇔ production mask table
// ============================================================================

/// The independent contract model and the production mask table must agree
/// for `SubmitBoundGateDecision`: zero-mask, disjoint from the reserved
/// global mask (Contract §2.2, INV-6).
#[kani::proof]
fn submit_bound_gate_decision_mask_model_matches_production() {
    let command = IpcCommand::SubmitBoundGateDecision;

    // INV-6 for the new command: model mask disjoint from 0xFF00.
    kani::assert(
        (valid_mask_model(command) & RESERVED_GLOBAL_MASK) == 0,
        "sbgd: model mask disjoint from reserved global mask (INV-6)",
    );

    // Independent verification: model mask == production mask table.
    kani::assert(
        valid_mask_model(command) == CommandFlags::valid_mask(command),
        "sbgd: model valid_mask == production CommandFlags::valid_mask",
    );
    kani::assert(
        valid_mask_model(command) == 0x0000,
        "sbgd: contract specifies a zero mask for SubmitBoundGateDecision",
    );

    // Production classification agrees with the harness zero-mask group.
    kani::assert(
        is_zero_mask_command(command),
        "sbgd: SubmitBoundGateDecision classified as zero-mask",
    );
    kani::assert(
        is_small_mask_command(command),
        "sbgd: zero mask is within the small-mask band",
    );
    kani::cover!(true, "sbgd: mask model verified against production");
}

// ============================================================================
// vb-vbdhm: SubmitBoundGateDecision full-u16 validate differential
// ============================================================================

/// Full-u16 differential: the contract model and the REAL production
/// `CommandFlags::validate` must classify every flag value identically for
/// `SubmitBoundGateDecision`, including the error variant and its fields
/// (Contract §2.1, §2.4, TB-VB39JP-001).
#[kani::proof]
fn submit_bound_gate_decision_validate_matches_production() {
    let command = IpcCommand::SubmitBoundGateDecision;
    let raw_flags: u16 = kani::any();

    let model = validate_flags_model(command, raw_flags);
    let prod = CommandFlags::validate(command, raw_flags);

    kani::assert(
        model.is_valid() == prod.is_ok(),
        "sbgd-validate: model validity == production validate outcome",
    );

    match model {
        FlagCheckResult::Valid => {
            kani::cover!(true, "sbgd-validate: flags=0 accepted by production");
            kani::assert(
                raw_flags == 0,
                "sbgd-validate: zero mask accepts only flags=0",
            );
            match prod {
                Ok(flags) => kani::assert(
                    flags.command() == command && flags.as_u16() == 0,
                    "sbgd-validate: validated flags carry the command and raw bits",
                ),
                Err(_) => {
                    kani::assert(
                        false,
                        "sbgd-validate: model-valid flags rejected by production",
                    );
                }
            }
        }
        FlagCheckResult::ReservedBitsSet { .. } => {
            kani::cover!(
                true,
                "sbgd-validate: reserved bits rejected by production (precedence)"
            );
            kani::assert(
                (raw_flags & RESERVED_GLOBAL_MASK) != 0,
                "sbgd-validate: ReservedBitsSet implies a reserved bit is set",
            );
            match prod {
                Err(IpcError::ReservedBitsSet {
                    command: err_cmd,
                    actual: err_actual,
                    reserved_mask: err_mask,
                }) => kani::assert(
                    err_cmd == command
                        && err_actual == raw_flags
                        && err_mask == RESERVED_GLOBAL_MASK,
                    "sbgd-validate: production ReservedBitsSet fields match the model",
                ),
                _ => kani::assert(
                    false,
                    "sbgd-validate: reserved bits must produce ReservedBitsSet",
                ),
            }
        }
        FlagCheckResult::InvalidFlags { .. } => {
            kani::cover!(
                true,
                "sbgd-validate: invalid low-byte flags rejected by production"
            );
            kani::assert(
                (raw_flags & RESERVED_GLOBAL_MASK) == 0 && raw_flags != 0,
                "sbgd-validate: InvalidFlags implies non-zero low-byte flags without reserved bits",
            );
            match prod {
                Err(IpcError::InvalidCommandFlags {
                    command: err_cmd,
                    flags: err_flags,
                }) => kani::assert(
                    err_cmd == command && err_flags == raw_flags,
                    "sbgd-validate: production InvalidCommandFlags fields match the model",
                ),
                _ => kani::assert(
                    false,
                    "sbgd-validate: invalid flags must produce InvalidCommandFlags",
                ),
            }
        }
    }
}

// ============================================================================
// vb-vbdhm: every production command has an independently verified mask
// ============================================================================

/// Every production wire command (`1..=11` plus `SubmitBoundGateDecision`)
/// must have its production `CommandFlags` validation differentially
/// verified against the contract model over the full u16 flag space, with
/// exact error-variant fields (Contract §2.1, §2.2, §2.4).
#[kani::proof]
fn production_command_flags_matches_model_all_commands() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = match IpcCommand::from_u16(cmd_raw) {
        Ok(cmd) => cmd,
        Err(_) => return,
    };
    let raw_flags: u16 = kani::any();

    let model = validate_flags_model(command, raw_flags);
    let prod = CommandFlags::validate(command, raw_flags);

    kani::cover!(true, "all-cmds: production validate exercised");

    // Mask-table independence: production mask == model mask (INV-6).
    kani::assert(
        CommandFlags::valid_mask(command) == valid_mask_model(command),
        "all-cmds: production valid_mask == model valid_mask",
    );

    // Validity classification must agree in every branch.
    kani::assert(
        model.is_valid() == prod.is_ok(),
        "all-cmds: model validity == production validate outcome",
    );

    if model.is_reserved_bits_set() {
        kani::assert(
            matches!(
                prod,
                Err(IpcError::ReservedBitsSet {
                    command: err_cmd,
                    actual: err_actual,
                    reserved_mask: err_mask,
                }) if err_cmd == command
                    && err_actual == raw_flags
                    && err_mask == RESERVED_GLOBAL_MASK
            ),
            "all-cmds: reserved bits produce production ReservedBitsSet with matching fields",
        );
    } else if model.is_invalid_flags() {
        kani::assert(
            matches!(
                prod,
                Err(IpcError::InvalidCommandFlags {
                    command: err_cmd,
                    flags: err_flags,
                }) if err_cmd == command && err_flags == raw_flags
            ),
            "all-cmds: invalid flags produce production InvalidCommandFlags with matching fields",
        );
    } else {
        kani::assert(
            matches!(prod, Ok(flags)
                if flags.command() == command && flags.as_u16() == raw_flags),
            "all-cmds: valid flags produce production CommandFlags with the raw bits",
        );
    }
}