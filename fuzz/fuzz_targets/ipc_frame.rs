#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some((limit, bytes)) = data.split_first() {
        let slots = usize::from(*limit);
        if let Ok(count) = vb_ipc::server::handlers::runs::fuzz_submit_count(bytes, slots) {
            assert!(count <= slots);
            if !bytes.is_empty() {
                let mut extended = bytes.to_vec();
                extended.push(0);
                assert!(
                    vb_ipc::server::handlers::runs::fuzz_submit_count(&extended, slots).is_err()
                );
            }
        }
    }
    if let Ok(response) = vb_ipc::client::IpcClient::fuzz_response(data) {
        let mut extended = data.to_vec();
        extended.push(0);
        assert!(vb_ipc::client::IpcClient::fuzz_response(&extended).is_err());
        if let Ok(canonical) = postcard::to_allocvec(&response) {
            assert!(vb_ipc::client::IpcClient::fuzz_response(&canonical).is_ok());
        }
    }
    let _magic = vb_ipc::server::helpers::validate_magic_early(data);
    if let Some((cut, bytes)) = data.split_first() {
        let mut buffer = bytes.to_vec();
        let _payload = vb_ipc::server::helpers::extract_payload(&mut buffer, usize::from(*cut));
    }
    if let Some(header_bytes) = data.first_chunk::<{ vb_ipc::IPC_HEADER_LEN }>() {
        match vb_ipc::frame::decode_frame_header(header_bytes) {
            Ok(decoded) => match decoded.encode() {
                Ok(encoded) => {
                    let version_bytes: [u8; 2] = encoded
                        .as_slice()
                        .get(4..6)
                        .and_then(|s| <[u8; 2]>::try_from(s).ok())
                        .unwrap_or([0u8; 2]);
                    let version = u16::from_le_bytes(version_bytes);
                    assert_eq!(
                        version,
                        vb_ipc::IPC_VERSION,
                        "decoded IpcFrameHeader re-encodes with version != IPC_VERSION"
                    );
                    assert_eq!(
                        encoded.as_slice(),
                        header_bytes.as_slice(),
                        "re-encoded header must match original bytes"
                    );
                }
                Err(encode_error) => {
                    assert!(fuzz_lib::assert_typed_ipc_error(encode_error));
                }
            },
            Err(decode_error) => {
                assert!(fuzz_lib::assert_typed_ipc_error(decode_error));
            }
        }
    }

    fuzz_lib::fuzz_ipc_frame(data);
});
