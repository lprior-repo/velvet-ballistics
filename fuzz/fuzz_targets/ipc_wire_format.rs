
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() >= 4 {
        match vb_ipc::validate_frame_magic(data) {
            Ok(()) => {
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }

    if data.len() == vb_ipc::IPC_HEADER_LEN {
        let Ok(header_bytes): Result<&[u8; vb_ipc::IPC_HEADER_LEN], _> = data.try_into() else {
            return;
        };
        match vb_ipc::decode_frame_header(header_bytes) {
            Ok(decoded) => {
                match decoded.encode() {
                    Ok(encoded) => {
                        assert_eq!(
                            encoded.as_slice(),
                            data,
                            "re-encoded header must match original"
                        );

                        if let Some(version_bytes) = encoded
                            .as_slice()
                            .get(4..6)
                            .and_then(|s| <[u8; 2]>::try_from(s).ok())
                        {
                            let version = u16::from_le_bytes(version_bytes);
                            assert_eq!(
                                version,
                                vb_ipc::IPC_VERSION,
                                "re-encoded version must match IPC_VERSION"
                            );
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

    if let Some((header_bytes, payload)) = data.split_first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>()
        && let Ok(header) = vb_ipc::decode_frame_header(header_bytes)
    {
        let payload_len_matches =
            usize::try_from(header.payload_len).is_ok_and(|expected| payload.len() == expected);
        if !payload_len_matches {
            if !payload.is_empty() {
                let result = vb_ipc::decode_frame_payload(&header, payload);
                if let Err(e) = result {
                    assert!(fuzz_lib::assert_typed_ipc_error(e));
                }
            }
        }
    }

    if let Some(header_bytes) = data.first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>()
        && let Ok(header) = vb_ipc::decode_frame_header(header_bytes)
    {
        match vb_ipc::validate_frame_bounds(&header, vb_ipc::MaxPayloadBytes::DEFAULT) {
            Ok(()) => {
            }
            Err(e) => {
                assert!(fuzz_lib::assert_typed_ipc_error(e));
            }
        }
    }
});
