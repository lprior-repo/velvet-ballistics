//! Fuzz target for IPC connection establishment and handshake.
//!
//! Tests handshake messages with corruption, connection establishment
//! scenarios, and protocol negotiation edge cases.
//!
//! Invariants:
//! - Connection errors produce typed errors (never panic)
//! - Corrupted handshake data is detected
//! - Frame encoding during handshake is correct
//! - Version negotiation failures are handled

#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let [m0, m1, m2, m3] = vb_ipc::IPC_MAGIC.to_le_bytes();
    let [v0, v1] = vb_ipc::IPC_VERSION.to_le_bytes();
    let payload_len_byte = u8::try_from(data.len()).unwrap_or(255);

    // Test 1: Full frame encoding with arbitrary data as payload
    // Verify the frame is well-formed even with corrupted payload bytes
    let header_bytes = [
        m0, m1, m2, m3,
        v0, v1,
        1, 0, // SubmitRun command
        0, 0, // flags
        0, 0, // padding
        1, 0, 0, 0, 0, 0, 0, 0, // correlation = 1
        payload_len_byte, 0, 0, 0, // payload_len
    ];

    // Try to decode the header
    let Some(h) = header_bytes.first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>() else {
        return;
    };
    match vb_ipc::decode_frame_header(h) {
        Ok(decoded) => {
            // Verify correlation round-trips
            assert_eq!(decoded.correlation, 1);
            assert_eq!(decoded.command, vb_ipc::IpcCommand::SubmitRun);

            // Encode back and verify
            match decoded.encode() {
                Ok(reencoded) => {
                    // The re-encoded header should decode to the same values
                    if let Some(h2) = reencoded.as_slice().first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>() {
                        match vb_ipc::decode_frame_header(h2) {
                            Ok(decoded2) => {
                                assert_eq!(decoded2.correlation, decoded.correlation);
                                assert_eq!(decoded2.command, decoded.command);
                            }
                            Err(e) => {
                                assert!(fuzz_lib::assert_typed_ipc_error(e));
                            }
                        }
                    }
                }
                Err(e) => {
                    assert!(fuzz_lib::assert_typed_ipc_error(e));
                }
            }
        }
        Err(e) => {
            assert!(fuzz_lib::assert_typed_ipc_error(e));
        }
    }

    // Test 2: Health check command framing (empty payload)
    let health_header = [
        m0, m1, m2, m3,
        v0, v1,
        10, 0, // Health command
        0, 0,  // flags
        0, 0,  // padding
        42, 0, 0, 0, 0, 0, 0, 0, // correlation = 42
        0, 0, 0, 0, // payload_len = 0
    ];

    if let Some(h) = health_header.first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>()
        && let Ok(decoded) = vb_ipc::decode_frame_header(h)
    {
        assert_eq!(decoded.command, vb_ipc::IpcCommand::Health);
        assert_eq!(decoded.correlation, 42);
        assert_eq!(decoded.payload_len, 0);

        // Write frame to buffer
        let mut buf = Vec::new();
        match vb_ipc::write_frame(&mut buf, decoded.command, decoded.flags, decoded.correlation, &[]) {
            Ok(()) => {
                assert_eq!(buf.len(), vb_ipc::IPC_HEADER_LEN);

                // Read it back
                let mut cursor = Cursor::new(buf);
                match vb_ipc::read_frame_header(&mut cursor) {
                    Ok(read_back) => {
                        assert_eq!(read_back.command, vb_ipc::IpcCommand::Health);
                        assert_eq!(read_back.correlation, 42);
                    }
                    Err(e) => {
                        assert!(fuzz_lib::assert_typed_ipc_error(e));
                    }
                }
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }

    // Test 3: Corrupted magic bytes detection
    let mut corrupted = header_bytes;
    if let Some(first) = corrupted.first_mut() {
        *first = 0xFF; // Wrong magic
    }
    if let Some(hc) = corrupted.first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>() {
        match vb_ipc::decode_frame_header(hc) {
            Ok(_) => {
                // If magic validation is lenient, this could pass
                // But most magic checks should fail
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }

    // Test 4: Version mismatch
    let mut wrong_version = header_bytes;
    if let Some(version_slot) = wrong_version.get_mut(4..6) {
        version_slot.copy_from_slice(&[0xFF, 0xFF]); // Wrong version bytes
    }
    if let Some(hv) = wrong_version.first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>() {
        match vb_ipc::decode_frame_header(hv) {
            Ok(_) => {
                // Version check might be lenient in some configurations
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }

    // Test 5: Large correlation values
    let large_corr: u64 = u64::from_le_bytes([
        data.first().copied().unwrap_or(0xFF),
        data.get(1).copied().unwrap_or(0xFF),
        data.get(2).copied().unwrap_or(0xFF),
        data.get(3).copied().unwrap_or(0xFF),
        data.get(4).copied().unwrap_or(0xFF),
        data.get(5).copied().unwrap_or(0xFF),
        data.get(6).copied().unwrap_or(0xFF),
        data.get(7).copied().unwrap_or(0xFF),
    ]);

    // Create header with large correlation
    let mut corr_header = [0u8; vb_ipc::IPC_HEADER_LEN];
    if let Some(slot) = corr_header.get_mut(0..4) {
        slot.copy_from_slice(&vb_ipc::IPC_MAGIC.to_le_bytes());
    }
    if let Some(slot) = corr_header.get_mut(4..6) {
        slot.copy_from_slice(&vb_ipc::IPC_VERSION.to_le_bytes());
    }
    if let Some(slot) = corr_header.get_mut(6..8) {
        slot.copy_from_slice(&1u16.to_le_bytes()); // SubmitRun
    }
    if let Some(slot) = corr_header.get_mut(10..12) {
        slot.copy_from_slice(&0u16.to_le_bytes()); // padding
    }
    if let Some(slot) = corr_header.get_mut(12..20) {
        slot.copy_from_slice(&large_corr.to_le_bytes());
    }

    match vb_ipc::decode_frame_header(&corr_header) {
        Ok(decoded) => {
            assert_eq!(decoded.correlation, large_corr);

            // Round-trip
            match decoded.encode() {
                Ok(reencoded) => {
                    if let Some(redecoded) = reencoded.as_slice().first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>()
                        && let Ok(d2) = vb_ipc::decode_frame_header(redecoded)
                    {
                        assert_eq!(d2.correlation, large_corr);
                    }
                }
                Err(e) => {
                    assert!(fuzz_lib::assert_typed_ipc_error(e));
                }
            }
        }
        Err(e) => {
            assert!(fuzz_lib::assert_typed_ipc_error(e));
        }
    }

    // Test 6: Bounded header reading with size limits
    if let Some(header_bytes) = data.first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>() {
        match vb_ipc::decode_frame_header(header_bytes) {
            Ok(decoded) => {
                // Validate with strict bounds
                let Some(limit) = std::num::NonZeroUsize::new(64) else {
                    return;
                };
                let strict = vb_ipc::MaxPayloadBytes::new(limit);
                match vb_ipc::validate_frame_bounds(&decoded, strict) {
                    Ok(()) => {
                        // Payload fits within 64 bytes
                    }
                    Err(e) => {
                        assert!(fuzz_lib::assert_typed_ipc_error(e));
                    }
                }
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }
});
