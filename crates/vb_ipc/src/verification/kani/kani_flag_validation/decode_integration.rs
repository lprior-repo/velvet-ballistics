use super::*;

#[kani::proof]
fn decode_roundtrip_valid_flags() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = match IpcCommand::from_u16(cmd_raw) {
        Ok(cmd) => cmd,
        Err(_) => return,
    };

    let flags: u16 = kani::any();
    kani::assume(validate_flags_model(command, flags).is_valid());

    let correlation: u64 = kani::any();

    let payload_len: u32 = kani::any();
    kani::assume(usize::try_from(payload_len).is_ok_and(|n| n <= MaxPayloadBytes::DEFAULT.get()));

    let header = IpcFrameHeader::new(command, flags, correlation, payload_len);
    let encoded = match header.encode() {
        Ok(bytes) => {
            kani::cover!(true, "decode_valid: encode succeeded path");
            bytes
        }
        Err(_) => {
            kani::cover!(true, "decode_valid: encode failed (should not happen)");
            kani::assert(false, "encode failed unexpectedly for valid-flag header");
            return;
        }
    };

    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);

    match decoded {
        Ok(decoded_header) => {
            kani::cover!(
                true,
                "decode_valid: decode Ok path — valid flags roundtrip succeeds"
            );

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
            kani::assert(false, "decode rejected model-valid flags (should succeed)");
        }
    }
}

#[kani::proof]
fn decode_rejects_invalid_flags() {
    let cmd_raw: u16 = kani::any();
    assume_known_wire_command(cmd_raw);
    let command = match IpcCommand::from_u16(cmd_raw) {
        Ok(cmd) => cmd,
        Err(_) => return,
    };

    let flags: u16 = kani::any();

    let correlation: u64 = kani::any();

    let payload_len: u32 = kani::any();
    kani::assume(usize::try_from(payload_len).is_ok_and(|n| n <= MaxPayloadBytes::DEFAULT.get()));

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

    let decoded = IpcFrameHeader::decode(&encoded, MaxPayloadBytes::DEFAULT);

    let model = validate_flags_model(command, flags);

    match decoded {
        Ok(decoded_header) => {
            kani::cover!(true, "decode_reject: decode returned Ok path");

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
            kani::cover!(true, "decode_reject: decode returned Err path");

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
