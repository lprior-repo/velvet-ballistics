#[test]
fn serve_ipc_delegates_to_poll_once() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("serve_ipc_basic");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let result = serve_ipc(&mut server, &mut runtime, Some(Duration::ZERO));

    proptest::prop_assert_eq!(
        result,
        Ok(true),
        "serve_ipc with no events should return Ok(true)"
    );
    Ok(())
}

#[test]
fn server_processes_health_command_from_client() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("health_cmd");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let frame = build_frame(IpcCommand::Health, 1, &[]);
    client.write_all(&frame)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header_bytes = read_exact_timeout(&mut client, IPC_HEADER_LEN);
    let response_header = response_header_bytes?;

    let magic = u32::from_le_bytes(
        response_header
            .get(..4)
            .and_then(|s| <[u8; 4]>::try_from(s).ok())
            .unwrap_or([0; 4]),
    );
    proptest::prop_assert_eq!(magic, IPC_MAGIC, "response should have valid magic");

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
            Ok(IpcResponse::Healthy) => {}
            Ok(other) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected Healthy response, got {other:?}"
                )));
            }
            Err(e) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "response payload decode failed: {e}"
                )));
            }
        }
    }
    proptest::prop_assert_eq!(
        server.client_count(),
        1,
        "valid health frame must keep the client connected"
    );
    Ok(())
}

#[test]
fn server_handles_client_disconnect_gracefully() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("client_disconnect");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    {
        let _client = make_client(&path)?;
        server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    }

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));
    proptest::prop_assert!(
        result.is_ok(),
        "poll after client disconnect should succeed"
    );
    proptest::prop_assert_eq!(
        server.client_count(),
        0,
        "client should be removed after disconnect"
    );
    Ok(())
}

#[test]
fn slow_client_partial_frame_keeps_read_buffer_bounded() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("slow_client_partial_frame");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let header = IpcFrameHeader::new(
        IpcCommand::Health,
        0,
        77,
        u32::try_from(MaxPayloadBytes::DEFAULT.get())?,
    );
    let header_bytes = header.encode()?;
    client.write_all(&header_bytes)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    proptest::prop_assert_eq!(
        server.clients.len(),
        1,
        "slow client with partial bounded frame should remain connected"
    );
    let connection = server
        .clients
        .values()
        .next()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing connection"))?;
    proptest::prop_assert_eq!(
        connection.read_buffer.len(),
        IPC_HEADER_LEN,
        "server must keep only received bytes, not allocate declared payload"
    );
    proptest::prop_assert!(
        connection.write_buffer.is_empty(),
        "partial frame must not produce a response before payload arrives"
    );
    Ok(())
}

#[test]
fn slow_client_oversized_frame_disconnects_without_unbounded_growth()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("slow_client_oversized_frame");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let oversized = u32::try_from(MaxPayloadBytes::DEFAULT.get())?
        .checked_add(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("overflow"))?;
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 78, oversized);
    let header_bytes = header.encode()?;
    client.write_all(&header_bytes)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    proptest::prop_assert!(
        server.clients.is_empty(),
        "oversized slow-client frame must be rejected by disconnecting the client"
    );
    Ok(())
}

#[test]
fn server_disconnects_invalid_magic_without_response() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("bad_magic");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let mut bad_header = [0u8; IPC_HEADER_LEN];
    bad_header[..4].copy_from_slice(&0u32.to_le_bytes());
    bad_header[4..6].copy_from_slice(&IPC_VERSION.to_le_bytes());
    bad_header[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());
    client.write_all(&bad_header)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    proptest::prop_assert!(
        server.clients.is_empty(),
        "invalid magic frame must disconnect the client without allocating a response"
    );
    Ok(())
}

#[test]
fn server_responds_with_error_for_unsupported_version() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("bad_version");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let mut bad_header = [0u8; IPC_HEADER_LEN];
    bad_header[..4].copy_from_slice(&IPC_MAGIC.to_le_bytes());
    bad_header[4..6].copy_from_slice(&99u16.to_le_bytes());
    bad_header[6..8].copy_from_slice(&IpcCommand::Health.as_u16().to_le_bytes());
    client.write_all(&bad_header)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header_bytes = read_exact_timeout(&mut client, IPC_HEADER_LEN);
    proptest::prop_assert!(
        response_header_bytes.is_ok(),
        "should read error response header"
    );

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
        proptest::prop_assert!(
            response_payload.is_ok(),
            "should read error response payload"
        );
        let payload = response_payload?;
        let decoded: Result<IpcResponse, _> = postcard::from_bytes(&payload);
        match decoded {
            Ok(IpcResponse::FrameError { message }) => {
                proptest::prop_assert!(
                    message.contains("version") || message.contains("unsupported"),
                    "frame error should mention unsupported version, got '{message}'"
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
