use super::impl_::MAX_CLIENTS;

#[test]
fn poll_admits_extra_client_without_stopping_when_at_capacity()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("max_clients");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut clients = Vec::with_capacity(MAX_CLIENTS);

    for _ in 0..MAX_CLIENTS {
        clients.push(make_client(&path));
        server.poll_once(&mut runtime, Some(Duration::from_millis(50)))?;
    }

    let mut extra = make_client(&path)?;
    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));
    proptest::prop_assert_eq!(result, Ok(true));
    proptest::prop_assert_eq!(server.client_count(), MAX_CLIENTS);
    proptest::prop_assert_eq!(server.rejected_clients(), 0);
    proptest::prop_assert_eq!(server.displaced_clients(), 1);
    let waiting = extra.read(&mut [0; 1]);
    proptest::prop_assert!(waiting.is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock));
    let idlest = clients.swap_remove(0);
    proptest::prop_assert_eq!(idlest?.read(&mut [0; 1])?, 0);
    Ok(())
}

#[test]
fn handle_readable_returns_false_on_would_block() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("read_would_block");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;
    server.accept_client()?;

    client.write_all(&[0x56, 0x42, 0x4C])?;
    client.flush()?;

    let result = server.handle_readable(1, &mut runtime, None);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "handle_readable should not error",
        ));
    };
    proptest::prop_assert_eq!(val, false, "should return false on WouldBlock");
    Ok(())
}

#[test]
fn handle_readable_returns_false_for_partial_header() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("partial_header");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;
    server.accept_client()?;

    let partial = &[0x54, 0x4C, 0x42, 0x56, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00];
    client.write_all(partial)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let result = server.handle_readable(1, &mut runtime, None);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "handle_readable should not error",
        ));
    };
    proptest::prop_assert_eq!(val, false, "should return false for partial header");
    Ok(())
}

#[test]
fn handle_readable_returns_false_for_complete_header_partial_payload()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("partial_payload");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;
    server.accept_client()?;

    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 1, 10);
    let header_bytes = header.encode()?;
    client.write_all(&header_bytes)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let result = server.handle_readable(1, &mut runtime, None);
    proptest::prop_assert_eq!(
        result,
        Ok(false),
        "should return false when payload incomplete"
    );
    Ok(())
}

#[test]
fn handle_readable_returns_true_when_client_disconnected() -> proptest::test_runner::TestCaseResult
{
    let path = temp_socket_path("read_zero");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    {
        let _client = make_client(&path)?;
        server.accept_client()?;
    }

    let result = server.handle_readable(1, &mut runtime, None);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "handle_readable should not error",
        ));
    };
    proptest::prop_assert_eq!(val, true, "should return true when client disconnected");
    Ok(())
}

#[test]
fn handle_writable_returns_false_on_would_block() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("write_would_block");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let _runtime = make_runtime()?;

    let _client = make_client(&path)?;
    server.accept_client()?;

    let stream = server
        .client_stream_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    let big_buf = vec![0u8; 1024 * 1024];
    let mut total = 0;
    loop {
        match stream.write(big_buf.get(total..).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("write cursor out of range")
        })?) {
            Ok(0) => break,
            Ok(n) => {
                total += n;
                if total >= big_buf.len() {
                    break;
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }

    let write_buf = server
        .client_write_buffer_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    write_buf.extend_from_slice(&[0xFF; 100]);

    let result = server.handle_writable(1);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "handle_writable should not error",
        ));
    };
    proptest::prop_assert_eq!(val, false, "should return false on WouldBlock");
    Ok(())
}

#[test]
fn handle_writable_drains_buffer_and_reregisters_readable() -> proptest::test_runner::TestCaseResult
{
    let path = temp_socket_path("write_drain");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let _runtime = make_runtime()?;

    let mut client = make_client(&path)?;
    server.accept_client()?;

    let write_buf = server
        .client_write_buffer_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    write_buf.extend_from_slice(&[0xAB; 10]);

    let result = server.handle_writable(1);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "handle_writable should not error",
        ));
    };
    proptest::prop_assert_eq!(val, false, "should return false after draining");

    proptest::prop_assert_eq!(
        server.client_write_buffer_mut(1).map(|b| b.len()),
        Some(0),
        "write_buffer should be empty"
    );

    let mut client_buf = [0u8; 10];
    let n = client.read(&mut client_buf)?;
    proptest::prop_assert_eq!(n, 10, "client should receive 10 bytes");
    proptest::prop_assert_eq!(
        &client_buf,
        &[0xAB; 10],
        "client should receive correct data"
    );
    Ok(())
}

#[test]
fn handle_writable_partial_write_leaves_remaining_bytes() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("write_partial");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let _runtime = make_runtime()?;

    let mut client = make_client(&path)?;
    server.accept_client()?;

    let stream = server
        .client_stream_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    let big_buf = vec![0u8; 1024 * 1024];
    let mut total = 0;
    loop {
        match stream.write(big_buf.get(total..).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("write cursor out of range")
        })?) {
            Ok(0) => break,
            Ok(n) => {
                total += n;
                if total >= big_buf.len() {
                    break;
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }

    let mut small_buf = [0u8; 1];
    let read_result = client.read(&mut small_buf);
    proptest::prop_assert_eq!(read_result.map_err(|e| e.to_string()), Ok(1));

    let write_buf = server
        .client_write_buffer_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    write_buf.extend(std::iter::repeat_n(0xCD, 10 * 1024 * 1024));

    let result = server.handle_writable(1);
    let Ok(val) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "handle_writable should not error",
        ));
    };
    proptest::prop_assert_eq!(val, false, "should return false after partial write");

    let remaining = server
        .client_write_buffer_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?
        .len();
    proptest::prop_assert!(
        remaining > 0,
        "write_buffer should have remaining bytes after partial write"
    );
    Ok(())
}

#[test]
fn handle_writable_preserves_broken_pipe_error() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("write_broken");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let _runtime = make_runtime()?;

    {
        let _client = make_client(&path)?;
        server.accept_client()?;
    }

    let write_buf = server
        .client_write_buffer_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    write_buf.extend_from_slice(&[0xFF; 10]);

    let error = server.handle_writable(1).err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("broken pipe must remain observable")
    })?;
    proptest::prop_assert!(
        matches!(error, IpcServerError::ResponseWriteFailed { source }
        if matches!(source.kind(), std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset)),
        "expected ResponseWriteFailed"
    );
    Ok(())
}

#[test]
fn remove_client_removes_from_internal_maps() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("remove_client");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let _runtime = make_runtime()?;

    let _client = make_client(&path)?;
    server.accept_client()?;

    proptest::prop_assert_eq!(server.client_count(), 1, "should have 1 client");

    server.remove_client(1);

    proptest::prop_assert_eq!(
        server.client_count(),
        0,
        "should have 0 clients after removal"
    );
    Ok(())
}

#[test]
fn poll_once_processes_readable_and_writable_for_same_client()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("poll_rw_same");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client = make_client(&path)?;
    server.accept_client()?;

    server.reregister_client(1, mio::Interest::READABLE | mio::Interest::WRITABLE)?;

    let frame = build_frame(IpcCommand::Health, 1, &[]);
    client.write_all(&frame)?;
    client.flush()?;

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));
    proptest::prop_assert_eq!(
        result.as_ref().map(|_| ()),
        Ok(()),
        "poll with readable+writable should succeed"
    );
    Ok(())
}

#[test]
fn poll_once_processes_multiple_simultaneous_events() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("poll_multi");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let mut client1 = make_client(&path)?;
    let mut client2 = make_client(&path)?;

    server.accept_client()?;
    server.accept_client()?;

    let frame1 = build_frame(IpcCommand::Health, 1, &[]);
    let frame2 = build_frame(IpcCommand::Health, 2, &[]);
    client1.write_all(&frame1)?;
    client2.write_all(&frame2)?;
    client1.flush()?;
    client2.flush()?;

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));
    result?;

    let header1 = read_exact_timeout(&mut client1, IPC_HEADER_LEN);
    proptest::prop_assert_eq!(
        header1?.len(),
        IPC_HEADER_LEN,
        "client 1 should get response"
    );

    let header2 = read_exact_timeout(&mut client2, IPC_HEADER_LEN);
    proptest::prop_assert_eq!(
        header2?.len(),
        IPC_HEADER_LEN,
        "client 2 should get response"
    );
    Ok(())
}

struct CleanupDir<'a>(&'a std::path::Path);

impl Drop for CleanupDir<'_> {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            let _diagnostic = writeln!(
                std::io::stderr().lock(),
                "cleanup remove_dir_all failed: {error}"
            );
        }
    }
}

#[test]
fn poll_once_with_resolver_uses_test_poll_error_when_set() -> proptest::test_runner::TestCaseResult
{
    let path = temp_socket_path("test_poll_error");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    server.set_test_poll_once_result(Err(IpcServerError::TooManyClients));

    let result = server.poll_once_with_resolver(&mut runtime, Some(Duration::ZERO), None);
    proptest::prop_assert_eq!(
        result,
        Err(IpcServerError::TooManyClients),
        "poll_once_with_resolver should return test_poll_error when set"
    );
    Ok(())
}

#[test]
fn poll_once_removes_client_when_writable_returns_true() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("poll_writable_true");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;

    let client = make_client(&path)?;
    server.accept_client()?;

    let write_buf = server
        .client_write_buffer_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    write_buf.extend_from_slice(&[0xFF; 100]);

    server.reregister_client(1, mio::Interest::READABLE | mio::Interest::WRITABLE)?;

    drop(client);

    let result = server.poll_once(&mut runtime, Some(Duration::from_millis(100)));
    proptest::prop_assert_eq!(result.as_ref().map(|_| ()), Ok(()), "poll should succeed");
    proptest::prop_assert_eq!(
        server.client_count(),
        0,
        "client should be removed after writable error"
    );
    Ok(())
}
