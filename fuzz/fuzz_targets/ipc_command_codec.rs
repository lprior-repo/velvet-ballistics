
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let bounded = vb_ipc::BoundedPayload::new(
        bytes::Bytes::from(data.to_vec()),
        vb_ipc::MaxPayloadBytes::DEFAULT,
    );
    match bounded {
        Ok(bp) => {
            match vb_ipc::codec::decode_payload(&bp) {
                Ok(decoded) => {
                    match vb_ipc::codec::encode_payload(&decoded, vb_ipc::MaxPayloadBytes::DEFAULT) {
                        Ok(encoded) => {
                            match vb_ipc::codec::decode_payload(&encoded) {
                                Ok(re_decoded) => {
                                    assert_eq!(
                                        decoded,
                                        re_decoded,
                                        "re-decoded payload must match original decoded value"
                                    );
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
                Err(e) => {
                    assert!(fuzz_lib::assert_typed_ipc_error(e));
                }
            }
        }
        Err(e) => {
            assert!(fuzz_lib::assert_typed_ipc_error(e));
        }
    }

    if let Some(&b0) = data.first() {
        let cmd_id = u16::from_le_bytes([b0, data.get(1).copied().unwrap_or(0)]);
        match vb_ipc::IpcCommand::from_u16(cmd_id) {
            Ok(cmd) => {
                let back = cmd.as_u16();
                let cmd2 = vb_ipc::IpcCommand::from_u16(back);
                assert!(cmd2.is_ok(), "to_u16/from_u16 round-trip failed for {:?}", cmd);
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }

    if let Some(&[b0, b1, b2, b3]) = data.first_chunk::<4>() {
        let cmd_id = u16::from_le_bytes([b0, b1]);
        let flags = u16::from_le_bytes([b2, b3]);

        if let Ok(cmd) = vb_ipc::IpcCommand::from_u16(cmd_id) {
            match vb_ipc::CommandFlags::validate(cmd, flags) {
                Ok(cf) => {
                    assert_eq!(cf.as_u16(), flags);
                    assert_eq!(cf.command(), cmd);
                }
                Err(e) => {
                    assert!(fuzz_lib::assert_typed_ipc_error(e));
                }
            }
        }
    }

    let bounded = vb_ipc::BoundedPayload::new(
        bytes::Bytes::from(data.to_vec()),
        vb_ipc::MaxPayloadBytes::DEFAULT,
    );
    match bounded {
        Ok(bp) => {
            assert!(bp.bytes().len() <= 1024);
        }
        Err(e) => {
            assert!(fuzz_lib::assert_typed_ipc_error(e));
        }
    }

    if let Some((header_bytes, rest)) = data.split_first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>() {
        let payload_bytes = if rest.is_empty() {
            bytes::Bytes::new()
        } else {
            bytes::Bytes::from(rest.to_vec())
        };

        match vb_ipc::decode_frame(header_bytes, payload_bytes, vb_ipc::MaxPayloadBytes::DEFAULT) {
            Ok(frame) => {
                if let Ok(expected_len) = usize::try_from(frame.header().payload_len) {
                    assert!(frame.payload().bytes().len() <= expected_len);
                }
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }
});
