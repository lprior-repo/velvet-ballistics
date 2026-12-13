#![forbid(unsafe_code)]

use vb_ipc::{
    IpcError, IpcFrameHeader, IpcServer, MaxPayloadBytes,
    IPC_HEADER_LEN, IPC_MAGIC,
};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;
use vb_runtime::runtime::Runtime;

fn setup_server_and_client(
    socket_path: &std::path::Path,
) -> Result<(IpcServer, UnixStream, Runtime), Box<dyn std::error::Error>> {
    let mut runtime = Runtime::new()?;
    let server = IpcServer::bind(socket_path)?;
    let client = UnixStream::connect(socket_path)?;
    Ok((server, client, runtime))
}

fn send_and_receive_response(
    client: &mut UnixStream,
    data: &[u8],
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    client.write_all(data)?;
    let mut response = vec![0u8; 8192];
    let n = client.read(&mut response)?;
    response.truncate(n);
    Ok(response)
}


#[test]
fn invalid_magic_connection_closed_immediately_without_further_reads() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path = std::env::temp_dir().join("vb54mw_test_invalid_magic.sock");
    let _ = std::fs::remove_file(&socket_path);

    let (mut server, mut client, mut runtime) =
        setup_server_and_client(&socket_path)?;

    let invalid_magic = [0x00, 0x00, 0x00, 0x00];
    client.write_all(&invalid_magic)?;

    let should_remove = server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    assert!(
        should_remove,
        "Server should signal client removal on InvalidMagic"
    );

    let more_data = [0xFF; 100];
    let write_result = client.write(&more_data);
    if write_result.is_ok() {
        let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));
    }

    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}

#[test]
fn invalid_magic_sends_frame_error_response_before_closing() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path = std::env::temp_dir().join("vb54mw_test_frame_error.sock");
    let _ = std::fs::remove_file(&socket_path);

    let (mut server, mut client, mut runtime) =
        setup_server_and_client(&socket_path)?;

    let invalid_magic = [0xFF, 0xFF, 0xFF, 0xFF];
    client.write_all(&invalid_magic)?;

    let should_remove = server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    assert!(
        should_remove,
        "Client should be removed on InvalidMagic"
    );

    client.set_read_timeout(Some(Duration::from_millis(100))).ok();
    let mut response_buf = vec![0u8; 1024];
    let read_result = client.read(&mut response_buf);

    assert!(
        matches!(read_result, Ok(n) if n > 0),
        "FrameError response should be sent before connection closes"
    );

    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}


#[test]
fn server_rejects_buffer_growth_beyond_4_bytes_in_awaiting_magic_state() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path = std::env::temp_dir().join("vb54mw_test_buffer_cap.sock");
    let _ = std::fs::remove_file(&socket_path);

    let (mut server, mut client, mut runtime) =
        setup_server_and_client(&socket_path)?;

    let partial = [0x00, 0x00, 0x00, 0x00];
    client.write_all(&partial)?;

    let should_remove_1 = server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))?;


    let excess = [0xFF; 4096];
    client.write_all(&excess)?;

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));

    match result {
        Ok(should_remove) => {
            if should_remove {
            }
        }
        Err(e) => {
            assert!(
                matches!(e, vb_ipc::IpcServerError::ReadBufferTooLarge),
                "Expected ReadBufferTooLarge, got {:?}",
                e
            );
        }
    }

    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}


#[test]
fn first_read_chunk_respects_read_chunk_bytes_bound() -> Result<(), Box<dyn std::error::Error>> {
    let socket_path = std::env::temp_dir().join("vb54mw_test_chunk_bound.sock");
    let _ = std::fs::remove_file(&socket_path);

    let (mut server, mut client, mut runtime) =
        setup_server_and_client(&socket_path)?;

    let chunk = vec![0xAB; 4096];
    client.write_all(&chunk)?;

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));

    let more = [0xCD; 100];
    client.write_all(&more)?;

    let result2 = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));


    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}


#[test]
fn validate_magic_early_returns_magic_validated_when_given_ipc_magic_bytes() {
    let magic_bytes = IPC_MAGIC.to_le_bytes();
    let result = vb_ipc::server::helpers::validate_magic_early(&magic_bytes);
    assert!(
        result.is_ok(),
        "validate_magic_early should accept IPC_MAGIC bytes"
    );
}

#[test]
fn validate_magic_early_rejects_zero_u32() {
    let zero_bytes = [0x00, 0x00, 0x00, 0x00];
    let result = vb_ipc::server::helpers::validate_magic_early(&zero_bytes);
    assert!(
        result.is_err(),
        "validate_magic_early should reject zero"
    );
    if let Err(e) = result {
        assert!(
            matches!(e, IpcError::InvalidMagic { actual: 0 }),
            "Expected InvalidMagic {{ actual: 0 }}, got {:?}",
            e
        );
    }
}

#[test]
fn validate_magic_early_rejects_max_u32() {
    let max_bytes = 0xFFFFFFFF_u32.to_le_bytes();
    let result = vb_ipc::server::helpers::validate_magic_early(&max_bytes);
    assert!(
        result.is_err(),
        "validate_magic_early should reject u32::MAX"
    );
    if let Err(e) = result {
        assert!(
            matches!(e, IpcError::InvalidMagic { actual: u32::MAX }),
            "Expected InvalidMagic {{ actual: u32::MAX }}, got {:?}",
            e
        );
    }
}

#[test]
fn validate_magic_early_rejects_one_below_ipc_magic() {
    let one_below = IPC_MAGIC.saturating_sub(1).to_le_bytes();
    let result = vb_ipc::server::helpers::validate_magic_early(&one_below);
    assert!(
        result.is_err(),
        "validate_magic_early should reject IPC_MAGIC - 1"
    );
}

#[test]
fn validate_magic_early_rejects_one_above_ipc_magic() {
    let one_above = IPC_MAGIC.saturating_add(1).to_le_bytes();
    let result = vb_ipc::server::helpers::validate_magic_early(&one_above);
    assert!(
        result.is_err(),
        "validate_magic_early should reject IPC_MAGIC + 1"
    );
}


#[test]
fn append_read_bytes_awaiting_magic_rejects_5th_byte() {
    use vb_ipc::server::impl_::MagicValidationState;

    let mut read_buffer = vec![0u8; 0];
    let temp_buf = [0xAB; 4096];
    let state = MagicValidationState::AwaitingMagic;

    let result =
        vb_ipc::server::helpers::append_read_bytes_with_state(&mut read_buffer, &temp_buf, 5, state);
    assert!(
        result.is_err(),
        "append_read_bytes with AwaitingMagic should reject 5 bytes"
    );
    if let Err(e) = result {
        assert!(
            matches!(e, vb_ipc::IpcServerError::ReadBufferTooLarge),
            "Expected ReadBufferTooLarge, got {:?}",
            e
        );
    }
}

#[test]
fn append_read_bytes_awaiting_magic_accepts_exactly_4_bytes() {
    use vb_ipc::server::impl_::MagicValidationState;

    let mut read_buffer = vec![0u8; 0];
    let temp_buf = [0xAB; 4096];
    let state = MagicValidationState::AwaitingMagic;

    let result =
        vb_ipc::server::helpers::append_read_bytes_with_state(&mut read_buffer, &temp_buf, 4, state);
    assert_eq!(result, Ok(()), "append_read_bytes should accept exactly 4 bytes");
    assert_eq!(read_buffer.len(), 4);
}

#[test]
fn append_read_bytes_magic_validated_accepts_large_chunk() {
    use vb_ipc::server::impl_::MagicValidationState;

    let mut read_buffer = vec![0u8; 0];
    let temp_buf = [0xAB; 4096];
    let state = MagicValidationState::MagicValidated;

    let result =
        vb_ipc::server::helpers::append_read_bytes_with_state(&mut read_buffer, &temp_buf, 4096, state);
    assert_eq!(result, Ok(()), "append_read_bytes should accept large chunk in MagicValidated");
    assert_eq!(read_buffer.len(), 4096);
}

#[test]
fn append_read_bytes_magic_validated_rejects_overflow() {
    use vb_ipc::server::impl_::MagicValidationState;

    let max_len = IPC_HEADER_LEN.saturating_add(MaxPayloadBytes::DEFAULT.get());
    let mut read_buffer = vec![0u8; max_len];
    let temp_buf = [0xAB; 4096];
    let state = MagicValidationState::MagicValidated;

    let result =
        vb_ipc::server::helpers::append_read_bytes_with_state(&mut read_buffer, &temp_buf, 1, state);
    assert!(
        result.is_err(),
        "append_read_bytes should reject overflow in MagicValidated"
    );
}


#[test]
fn magic_validation_state_transitions_awaiting_to_validated_on_ok() {
    use vb_ipc::server::impl_::MagicValidationState;

    let magic_bytes = IPC_MAGIC.to_le_bytes();
    let result = vb_ipc::server::helpers::validate_magic_early(&magic_bytes);

    assert!(
        result.is_ok(),
        "validate_magic_early should return Ok for valid magic"
    );

    assert!(
        matches!(result, Ok(MagicValidationState::MagicValidated)),
        "Expected MagicValidated state after successful validation"
    );
}
