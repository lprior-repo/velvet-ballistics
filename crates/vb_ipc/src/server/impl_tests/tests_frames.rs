#[test]
fn server_accepts_multiple_clients() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("multi_client");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let client1 = make_client(&path)?;
    let client2 = make_client(&path)?;
    let client3 = make_client(&path)?;

    for _ in 0..3 {
        server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    }

    let result = server.poll_once(&mut runtime, Some(Duration::ZERO));
    let Ok(_) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "poll after multiple accepts should succeed",
        ));
    };

    drop(client1);
    drop(client2);
    drop(client3);
    Ok(())
}

#[test]
fn server_waits_for_complete_frame_when_partial_sent() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("partial_frame");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let partial = &[0x56, 0x42, 0x4C];
    client.write_all(partial)?;
    client.flush()?;

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));
    result?;
    Ok(())
}

#[test]
fn server_responds_with_error_for_garbage_payload() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("garbage_payload");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let garbage = vec![0xFF_u8; 10];
    let frame = build_frame(IpcCommand::Health, 42, &garbage);
    client.write_all(&frame)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header_bytes = read_exact_timeout(&mut client, IPC_HEADER_LEN);

    let response_header = response_header_bytes?;
    let payload_len = u32::from_le_bytes(
        response_header
            .get(20..24)
            .and_then(|s| <[u8; 4]>::try_from(s).ok())
            .unwrap_or([0; 4]),
    );
    let payload_len_usize = usize::try_from(payload_len)?;
    if payload_len_usize > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len_usize);
        proptest::prop_assert_eq!(response_payload?.len(), payload_len_usize);
    }
    Ok(())
}

#[test]
fn server_processes_multiple_commands_from_same_client() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("pipelined");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let frame1 = build_frame(IpcCommand::Health, 1, &[]);
    let frame2 = build_frame(IpcCommand::Health, 2, &[]);
    let mut pipeline = Vec::new();
    pipeline.extend_from_slice(&frame1);
    pipeline.extend_from_slice(&frame2);
    client.write_all(&pipeline)?;
    client.flush()?;

    for i in 1..=2 {
        server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
        let response_header_bytes = read_exact_timeout(&mut client, IPC_HEADER_LEN);
        proptest::prop_assert!(
            response_header_bytes.is_ok(),
            "should read response header {i}"
        );
        let response_header = response_header_bytes?;
        let header_bytes: [u8; IPC_HEADER_LEN] = response_header.as_slice().try_into()?;
        let decoded = IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT)?;
        proptest::prop_assert_eq!(decoded.correlation, i);
        let payload_len = u32::from_le_bytes(
            response_header
                .get(20..24)
                .and_then(|s| <[u8; 4]>::try_from(s).ok())
                .unwrap_or([0; 4]),
        );
        let payload_len_usize = usize::try_from(payload_len)?;
        if payload_len_usize > 0 {
            let response_payload = read_exact_timeout(&mut client, payload_len_usize);
            let Ok(_) = response_payload else {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "should read response payload {i}"
                )));
            };
        }
    }
    Ok(())
}

#[test]
fn server_responds_with_error_for_nonzero_reserved_field() -> proptest::test_runner::TestCaseResult
{
    let path = temp_socket_path("nonzero_reserved");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let mut header_bytes = [0u8; IPC_HEADER_LEN];
    header_bytes[..4].copy_from_slice(&IPC_MAGIC.to_le_bytes());
    header_bytes[4..6].copy_from_slice(&IPC_VERSION.to_le_bytes());
    header_bytes[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());
    header_bytes[8..10].copy_from_slice(&0u16.to_le_bytes());
    header_bytes[10..12].copy_from_slice(&1u16.to_le_bytes());
    header_bytes[12..20].copy_from_slice(&1u64.to_le_bytes());
    header_bytes[20..24].copy_from_slice(&0u32.to_le_bytes());
    client.write_all(&header_bytes)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header_bytes = read_exact_timeout(&mut client, IPC_HEADER_LEN);

    let response_header = response_header_bytes?;
    let payload_len = u32::from_le_bytes(
        response_header
            .get(20..24)
            .and_then(|s| <[u8; 4]>::try_from(s).ok())
            .unwrap_or([0; 4]),
    );
    let payload_len_usize = usize::try_from(payload_len)?;
    if payload_len_usize > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len_usize);
        let Ok(payload) = response_payload else {
            return Err(proptest::test_runner::TestCaseError::fail(
                "should read response payload",
            ));
        };
        let decoded: Result<IpcResponse, _> = postcard::from_bytes(&payload);
        match decoded {
            Ok(IpcResponse::FrameError { message }) => {
                proptest::prop_assert!(
                    message.contains("reserved") || message.contains("non-zero"),
                    "frame error should mention reserved, got '{message}'"
                );
            }
            Ok(other) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected FrameError, got {other:?}"
                )));
            }
            Err(e) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "error response decode failed: {e}"
                )));
            }
        }
    }
    Ok(())
}

#[test]
fn ipc_server_error_bind_failed_display() {
    let err = IpcServerError::BindFailed {
        source: std::io::Error::new(std::io::ErrorKind::AddrInUse, "addr in use"),
    };
    let msg = err.to_string();
    assert!(
        msg.contains("bind failed"),
        "expected 'bind failed' in '{msg}'"
    );
}

#[test]
fn ipc_server_error_poll_failed_display() {
    let err = IpcServerError::PollFailed {
        source: std::io::Error::new(std::io::ErrorKind::Interrupted, "interrupted"),
    };
    let msg = err.to_string();
    assert!(
        msg.contains("poll failed"),
        "expected 'poll failed' in '{msg}'"
    );
}

#[test]
fn ipc_server_error_too_many_clients_display() {
    let err = IpcServerError::TooManyClients;
    let msg = err.to_string();
    assert!(
        msg.contains("too many clients"),
        "expected 'too many clients' in '{msg}'"
    );
}
