use super::*;

// ============================================================================
// PO-VB39JP-016: decode_flag_integration (POST-INTEGRATION)
// ============================================================================

/// POST-INTEGRATION harness: decode roundtrip with model-valid flags.
///
/// Tests: for any structurally valid header where flags pass the model
/// validation, decode succeeds and preserves all header fields.
#[kani::proof]
fn decode_roundtrip_valid_flags() {
    // --- Select command symbolically ---
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = match IpcCommand::from_u16(cmd_raw) {
        Ok(cmd) => cmd,
        Err(_) => return,
    };

    // --- Select flags symbolically, constrained to valid values ---
    let flags: u16 = kani::any();
    kani::assume(validate_flags_model(command, flags).is_valid());

    // --- Select correlation symbolically ---
    let correlation: u64 = kani::any();

    // --- Select payload_len symbolically, bounded ---
    let payload_len: u32 = kani::any();
    kani::assume(usize::try_from(payload_len).is_ok_and(|n| n <= MaxPayloadBytes::DEFAULT.get()));

    // Build and encode
    let header = IpcFrameHeader::new(command, flags, correlation, payload_len);
    let encoded = match header.encode() {
        Ok(bytes) => {
            kani::cover!(true, "decode_valid: encode succeeded path");
            bytes
        }
        Err(_) => {
            kani::cover!(true, "decode_valid: encode failed (should not happen)");
            // F-005: encode failure is a property violation
            kani::assert(false, "encode failed unexpectedly for valid-flag header");
            return;
        }
    };

    // Decode
    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);

    match decoded {
        Ok(decoded_header) => {
            kani::cover!(
                true,
                "decode_valid: decode Ok path — valid flags roundtrip succeeds"
            );

            // Verify roundtrip: all fields preserved
            kani::assert(
                decoded_header.command == command,
                "decode roundtrip valid flags: command preserved",
            );
            kani::assert(
                decoded_header.flags == flags,
                "decode roundtrip valid flags: flags preserved",
            );
            kani::assert(
                decoded_header.correlation == correlation,
                "decode roundtrip valid flags: correlation preserved",
            );
            kani::assert(
                decoded_header.payload_len == payload_len,
                "decode roundtrip valid flags: payload_len preserved",
            );

            // Verify the decoded flags still pass model validation
            let post_check = validate_flags_model(decoded_header.command, decoded_header.flags);
            kani::assert(
                post_check.is_valid(),
                "decoded flags still pass model validation (typestate invariant)",
            );
        }
        Err(_e) => {
            kani::cover!(
                true,
                "decode_valid: decode Err path — valid flags rejected (regression)"
            );
            // Decode should succeed for valid flags
            kani::assert(false, "decode rejected model-valid flags (should succeed)");
        }
    }
}

// ============================================================================
// PO-VB39JP-016: decode_rejects_invalid_flags (F-004: COMPLETED)
// ============================================================================
//
// POST-INTEGRATION NOTE (vb-vbdhm):
// The production `IpcFrameHeader::decode()` validates flags via
// `CommandFlags::validate()` (reserved global mask first, then the
// command-specific mask), and `IpcError::ReservedBitsSet` /
// `IpcError::InvalidCommandFlags` exist in production code.
//
// This harness verifies (Contract §2.1, §2.4, TB-VB39JP-001):
//   - Model-invalid flags with reserved bits → decode Err(ReservedBitsSet)
//   - Model-invalid low-byte flags → decode Err(InvalidCommandFlags)
//   - Model-valid flags → decode Ok with all header fields preserved
//   - Any mismatch in either direction fails the proof

#[kani::proof]
fn decode_rejects_invalid_flags() {
    // --- Select command symbolically ---
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = match IpcCommand::from_u16(cmd_raw) {
        Ok(cmd) => cmd,
        Err(_) => return,
    };

    // --- Select flags symbolically (FULL u16 range, including invalid) ---
    let flags: u16 = kani::any();

    // --- Select correlation symbolically ---
    let correlation: u64 = kani::any();

    // --- Select payload_len symbolically, bounded ---
    let payload_len: u32 = kani::any();
    kani::assume(usize::try_from(payload_len).is_ok_and(|n| n <= MaxPayloadBytes::DEFAULT.get()));

    // Build and encode header with potentially-invalid flags
    let header = IpcFrameHeader::new(command, flags, correlation, payload_len);
    let encoded = match header.encode() {
        Ok(bytes) => bytes,
        Err(_) => {
            kani::assert(
                false,
                "a fixed-size header must encode even with invalid flags",
            );
            return;
        }
    };

    // Decode through production code
    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);

    // Model prediction: what SHOULD happen (contract specification)
    let model = validate_flags_model(command, flags);

    match decoded {
        Ok(decoded_header) => {
            // Production decode returned Ok
            kani::cover!(true, "decode_reject: decode returned Ok path");

            // Verify roundtrip: decode preserves flags faithfully
            kani::assert(
                decoded_header.flags == flags,
                "decode preserves flags: roundtrip fidelity",
            );
            kani::assert(
                decoded_header.command == command,
                "decode preserves command: roundtrip fidelity",
            );
            kani::assert(
                decoded_header.correlation == correlation,
                "decode preserves correlation: roundtrip fidelity",
            );

            // POST-INTEGRATION: decode validates flags via
            // CommandFlags::validate, so an Ok decode with model-invalid
            // flags can only be a model/production mismatch.
            if model.is_valid() {
                kani::cover!(
                    true,
                    "decode_reject: Valid path — model and production agree"
                );
            } else {
                kani::cover!(
                    true,
                    "decode_reject: model-invalid flags but decode returned Ok (mismatch)"
                );
                kani::assert(
                    false,
                    "decode accepted model-invalid flags (flag validation mismatch)",
                );
            }
        }
        Err(e) => {
            // Production decode returned Err
            kani::cover!(true, "decode_reject: decode returned Err path");

            // POST-INTEGRATION: CommandFlags::validate is wired into
            // IpcFrameHeader::decode and IpcError::ReservedBitsSet /
            // IpcError::InvalidCommandFlags exist in production code.
            // A freshly encoded header passes every structural check
            // (magic, version, reserved field, payload bound), so the Err
            // can only come from flag validation, and the model prediction
            // must match the decode outcome exactly.
            if model.is_reserved_bits_set() {
                kani::cover!(
                    true,
                    "decode_reject: ReservedBitsSet path — model and production agree"
                );
                kani::assert(
                    matches!(
                        e,
                        IpcError::ReservedBitsSet {
                            command: err_cmd,
                            actual: err_actual,
                            reserved_mask: err_mask,
                        } if err_cmd == command
                            && err_actual == flags
                            && err_mask == RESERVED_GLOBAL_MASK
                    ),
                    "ReservedBitsSet predicted → decode returned ReservedBitsSet with matching fields",
                );
            } else if model.is_invalid_flags() {
                kani::cover!(
                    true,
                    "decode_reject: InvalidFlags path — model and production agree"
                );
                kani::assert(
                    matches!(
                        e,
                        IpcError::InvalidCommandFlags {
                            command: err_cmd,
                            flags: err_flags,
                        } if err_cmd == command && err_flags == flags
                    ),
                    "InvalidFlags predicted → decode returned InvalidCommandFlags with matching fields",
                );
            } else {
                kani::cover!(
                    true,
                    "decode_reject: model-valid flags but decode returned Err (mismatch)"
                );
                kani::assert(
                    false,
                    "decode rejected model-valid flags for a freshly encoded header",
                );
            }
        }
    }
}

// ============================================================================
// Sanity Checks: Model Self-Consistency
// ============================================================================

/// INV-6: valid_mask(C) & 0xFF00 == 0 for all commands.
#[kani::proof]
fn model_invariant_disjoint_masks() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = IpcCommand::from_u16(cmd_raw);

    match command {
        Ok(cmd) => {
            let mask = valid_mask_model(cmd);
            kani::assert(
                (mask & RESERVED_GLOBAL_MASK) == 0,
                "INV-6: valid_mask and reserved_global_mask are disjoint",
            );
            kani::cover!(true, "INV-6: mask disjointness verified for this command");
        }
        Err(_) => {
            kani::cover!(true, "INV-6: invalid command ID path (skipped)");
        }
    }
}

/// Zero flags always valid for every command.
#[kani::proof]
fn model_zero_flags_always_valid() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = IpcCommand::from_u16(cmd_raw);

    match command {
        Ok(cmd) => {
            let result = validate_flags_model(cmd, 0);
            kani::assert(
                result.is_valid(),
                "flags=0 must always be valid for any command",
            );
            kani::cover!(true, "zero-flags: valid for this command");
        }
        Err(_) => {
            kani::cover!(true, "zero-flags: invalid command ID path (skipped)");
        }
    }
}

/// validate_flags_model never panics for any input.
#[kani::proof]
fn model_flag_validation_no_panic() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let raw_flags: u16 = kani::any();

    let command = IpcCommand::from_u16(cmd_raw);
    match command {
        Ok(cmd) => {
            let _result = validate_flags_model(cmd, raw_flags);
            kani::cover!(true, "no_panic: full input space exercised without panic");
        }
        Err(_) => {
            kani::cover!(true, "no_panic: invalid command ID path (skipped)");
        }
    }
}

/// validate_production_impl never panics for any input.
#[kani::proof]
fn production_impl_no_panic() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let raw_flags: u16 = kani::any();

    let command = IpcCommand::from_u16(cmd_raw);
    match command {
        Ok(cmd) => {
            let _result = validate_production_impl(cmd, raw_flags);
            kani::cover!(
                true,
                "production_impl: full input space exercised without panic"
            );
        }
        Err(_) => {
            kani::cover!(true, "production_impl: invalid command ID path (skipped)");
        }
    }
}
