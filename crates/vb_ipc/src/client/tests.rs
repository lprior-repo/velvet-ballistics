#![forbid(unsafe_code)]

use super::{IpcClient, IpcClientError};
use crate::server::{IpcResponse, IpcServer};
use crate::tests::temp_socket_path;
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

fn query_workflow() -> Result<vb_core::workflow::CompiledWorkflow, vb_core::WorkflowError> {
    use vb_core::WorkflowDigest;
    use vb_core::ids::{SlotIdx, StepIdx};
    use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts, node};

    vb_core::workflow::CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("ipc-query"),
        digest: WorkflowDigest::from_bytes([8; 32]),
        nodes: Box::from([
            node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: vb_core::ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::ConstValue::I64(1)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        input_slots: Box::new([]),
        resource_contract: ResourceContract::DEFAULT,
    })
}

#[test]
fn connect_ipc_rejects_nonexistent_socket() -> proptest::test_runner::TestCaseResult {
    let error = IpcClient::connect(&temp_socket_path("absent"))
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "connecting to a nonexistent socket must fail",
            )
        })?;
    proptest::prop_assert!(
        matches!(&error, IpcClientError::ConnectFailed { source } if source.kind() == std::io::ErrorKind::NotFound),
        "expected ConnectFailed"
    );
    let message = error.to_string();
    proptest::prop_assert!(
        message.contains("connect failed"),
        "error message should mention connect failed, got: {message}"
    );
    Ok(())
}

#[test]
fn connect_ipc_returns_connect_failed_error_variant() {
    let path = temp_socket_path("absent");

    let result = IpcClient::connect(&path);

    assert!(
        matches!(result, Err(IpcClientError::ConnectFailed { .. })),
        "expected ConnectFailed, but result is {}",
        if result.is_ok() {
            "Ok"
        } else {
            "a different error"
        }
    );
}

#[test]
fn ipc_client_error_connect_failed_display() {
    let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "not found");
    let error = IpcClientError::ConnectFailed { source: io_err };

    let message = error.to_string();

    assert!(
        message.contains("connect failed"),
        "expected 'connect failed' in '{message}'"
    );
}

#[test]
fn ipc_client_error_io_error_display() {
    let io_err = std::io::Error::new(std::io::ErrorKind::BrokenPipe, "broken pipe");
    let error = IpcClientError::IoError { source: io_err };

    let message = error.to_string();

    assert!(
        message.contains("io error"),
        "expected 'io error' in '{message}'"
    );
}

#[test]
fn ipc_client_error_frame_error_display() {
    let ipc_err = crate::IpcError::InvalidMagic { actual: 99 };
    let error = IpcClientError::FrameError { source: ipc_err };

    let message = error.to_string();

    assert!(
        message.contains("frame error"),
        "expected 'frame error' in '{message}'"
    );
}

#[test]
fn ipc_client_error_encode_failed_display() {
    let error = IpcClientError::EncodeFailed;

    let message = error.to_string();

    assert!(
        message.contains("payload encode failed"),
        "expected 'payload encode failed' in '{message}'"
    );
}

#[test]
fn send_command_returns_connect_failed_when_socket_closed() {
    let path = temp_socket_path("send");
    let client = IpcClient::connect(&path);

    assert!(
        matches!(client, Err(IpcClientError::ConnectFailed { .. })),
        "expected ConnectFailed, but result is {}",
        if client.is_ok() {
            "Ok"
        } else {
            "a different error"
        }
    );
}

#[test]
fn recv_response_header_returns_error_without_server() {
    let path = temp_socket_path("recv");
    let client = IpcClient::connect(&path);

    assert!(
        matches!(client, Err(IpcClientError::ConnectFailed { .. })),
        "expected ConnectFailed, but result is {}",
        if client.is_ok() {
            "Ok"
        } else {
            "a different error"
        }
    );
}

#[test]
fn adversarial_connect_to_directory_returns_connect_failed() {
    let path = std::env::temp_dir();

    let result = IpcClient::connect(&path);

    assert!(
        matches!(result, Err(IpcClientError::ConnectFailed { .. })),
        "expected ConnectFailed, but result is {}",
        if result.is_ok() {
            "Ok"
        } else {
            "a different error"
        }
    );
}

#[test]
fn adversarial_connect_to_empty_path_returns_connect_failed() {
    let path = PathBuf::from("");

    let result = IpcClient::connect(&path);

    assert!(
        matches!(result, Err(IpcClientError::ConnectFailed { .. })),
        "expected ConnectFailed, but result is {}",
        if result.is_ok() {
            "Ok"
        } else {
            "a different error"
        }
    );
}

#[test]
fn adversarial_connect_to_nested_nonexistent_returns_connect_failed() {
    let path = temp_socket_path("missing").join("sub/s");

    let result = IpcClient::connect(&path);

    assert!(
        matches!(result, Err(IpcClientError::ConnectFailed { .. })),
        "expected ConnectFailed, but result is {}",
        if result.is_ok() {
            "Ok"
        } else {
            "a different error"
        }
    );
}

#[test]
fn adversarial_client_error_variants_are_distinct() {
    let connect_err = IpcClientError::ConnectFailed {
        source: std::io::Error::new(std::io::ErrorKind::NotFound, "not found"),
    };
    let io_err = IpcClientError::IoError {
        source: std::io::Error::new(std::io::ErrorKind::BrokenPipe, "broken pipe"),
    };
    let frame_err = IpcClientError::FrameError {
        source: crate::IpcError::InvalidMagic { actual: 0 },
    };
    let encode_err = IpcClientError::EncodeFailed;

    assert!(connect_err.to_string().contains("connect failed"));
    assert!(io_err.to_string().contains("io error"));
    assert!(frame_err.to_string().contains("frame error"));
    assert!(encode_err.to_string().contains("payload encode failed"));
}

struct CleanupPath<'a>(&'a std::path::Path);
impl Drop for CleanupPath<'_> {
    fn drop(&mut self) {
        if let Err(_cleanup_error) = std::fs::remove_file(self.0) {}
    }
}

fn make_runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
}

fn make_query_runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        trace_capacity: 1,
        ..ShardConfig::default()
    };
    Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
}

#[test]
fn send_command_with_valid_payload_succeeds() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("client");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = IpcClient::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    let payload = crate::IpcPayload::Health;
    client.send_command(crate::IpcCommand::Health, 1, &payload)?;
    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let (header, response) = client.recv_response(crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(header.correlation, 1);
    proptest::prop_assert_eq!(response, IpcResponse::Healthy);
    Ok(())
}

#[test]
fn list_events_with_stats_uses_real_ipc_and_reports_drops_with_monotonic_sequences()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("events-with-stats");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_query_runtime()?;
    runtime.submit_direct(vb_core::RunId::new(41), query_workflow()?)?;
    runtime.tick_all()?;

    let mut client = IpcClient::connect(&path)?;
    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    client.send_command(
        crate::IpcCommand::ListEventsWithStats,
        41,
        &crate::IpcPayload::ListEventsWithStats {
            run_id: vb_core::RunId::new(41),
            from_sequence: 0,
        },
    )?;
    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    let (header, response) = client.recv_response(crate::MaxPayloadBytes::DEFAULT)?;

    proptest::prop_assert_eq!(header.command, crate::IpcCommand::ListEventsWithStats);
    proptest::prop_assert_eq!(header.correlation, 41);
    let crate::server::IpcResponse::EventsWithStats { events, dropped } = response else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected EventsWithStats response",
        ));
    };
    proptest::prop_assert!(dropped > 0, "small trace ring should report dropped events");
    proptest::prop_assert!(!events.is_empty(), "query should return retained events");
    for [earlier, later] in events.array_windows() {
        proptest::prop_assert!(earlier.sequence < later.sequence);
    }
    Ok(())
}

#[test]
fn send_raw_sends_bytes_correctly() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    server_stream.set_read_timeout(Some(std::time::Duration::from_millis(100)))?;
    let mut client = IpcClient {
        stream: client_stream,
    };
    let payload = b"hello raw";
    client.send_raw(crate::IpcCommand::Health, 42, payload)?;

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN + payload.len()];
    server_stream.read_exact(&mut buf)?;

    let header = crate::IpcFrameHeader::decode(
        buf.get(..crate::IPC_HEADER_LEN)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("short header"))?
            .try_into()?,
        crate::MaxPayloadBytes::DEFAULT,
    )?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(header.correlation, 42);
    proptest::prop_assert_eq!(header.payload_len, u32::try_from(payload.len())?);
    proptest::prop_assert_eq!(buf.get(crate::IPC_HEADER_LEN..), Some(payload.as_slice()));
    Ok(())
}

#[test]
fn recv_response_header_reads_valid_header() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient {
        stream: client_stream,
    };

    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 7, 0);
    let encoded = header.encode()?;
    server_stream.write_all(&encoded)?;
    server_stream.flush()?;

    let received = client.recv_response_header_bounded(crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(received.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(received.correlation, 7);
    proptest::prop_assert_eq!(received.payload_len, 0);
    Ok(())
}

#[test]
fn recv_response_payload_reads_matching_payload() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient {
        stream: client_stream,
    };

    let payload = b"payload data";
    let header = crate::IpcFrameHeader::new(
        crate::IpcCommand::Health,
        0,
        1,
        u32::try_from(payload.len())?,
    );
    let encoded = header.encode()?;
    server_stream.write_all(&encoded)?;
    server_stream.write_all(payload)?;
    server_stream.flush()?;

    let received_header = client.recv_response_header_bounded(crate::MaxPayloadBytes::DEFAULT)?;
    let received_payload =
        client.recv_response_payload_bounded(&received_header, crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(received_payload, payload);
    Ok(())
}

#[test]
fn recv_response_returns_full_frame() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("client");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = IpcClient::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    client.health(99)?;
    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let (header, response) = client.recv_response(crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(header.correlation, 99);
    proptest::prop_assert_eq!(response, IpcResponse::Healthy);
    Ok(())
}

#[test]
fn health_sends_command_and_receives_healthy() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("client");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = IpcClient::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    client.health(101)?;
    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let (header, response) = client.recv_response(crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(header.correlation, 101);
    proptest::prop_assert_eq!(response, IpcResponse::Healthy);
    Ok(())
}

#[test]
fn shutdown_sends_shutdown_command() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("client");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = IpcClient::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    client.shutdown(202)?;
    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let (header, response) = client.recv_response(crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Shutdown);
    proptest::prop_assert_eq!(header.correlation, 202);
    proptest::prop_assert_eq!(response, IpcResponse::ShuttingDown);
    Ok(())
}

#[test]
fn send_command_writes_bytes_to_stream() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    server_stream.set_read_timeout(Some(std::time::Duration::from_millis(100)))?;
    let mut client = IpcClient {
        stream: client_stream,
    };
    let payload = crate::IpcPayload::Health;
    client.send_command(crate::IpcCommand::Health, 77, &payload)?;

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    server_stream.read_exact(&mut buf)?;
    let header =
        crate::IpcFrameHeader::decode(buf.as_slice().try_into()?, crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(header.correlation, 77);
    Ok(())
}

#[test]
fn health_writes_bytes_to_stream() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    server_stream.set_read_timeout(Some(std::time::Duration::from_millis(100)))?;
    let mut client = IpcClient {
        stream: client_stream,
    };
    client.health(88)?;

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    server_stream.read_exact(&mut buf)?;
    let header =
        crate::IpcFrameHeader::decode(buf.as_slice().try_into()?, crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(header.correlation, 88);
    Ok(())
}

#[test]
fn shutdown_writes_bytes_to_stream() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    server_stream.set_read_timeout(Some(std::time::Duration::from_millis(100)))?;
    let mut client = IpcClient {
        stream: client_stream,
    };
    client.shutdown(99)?;

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    server_stream.read_exact(&mut buf)?;
    let header =
        crate::IpcFrameHeader::decode(buf.as_slice().try_into()?, crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Shutdown);
    proptest::prop_assert_eq!(header.correlation, 99);
    Ok(())
}

#[test]
fn recv_response_header_fails_with_frame_error_on_bad_magic()
-> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient {
        stream: client_stream,
    };

    let mut bad_header = [0u8; crate::IPC_HEADER_LEN];
    bad_header[..4].copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
    server_stream.write_all(&bad_header)?;
    server_stream.flush()?;

    let result = client.recv_response_header_bounded(crate::MaxPayloadBytes::DEFAULT);
    let err = result.err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("expected invalid header to be rejected")
    })?;
    let msg = err.to_string();
    proptest::prop_assert!(
        msg.contains("frame error"),
        "expected frame error, got {msg}"
    );
    Ok(())
}

#[test]
fn recv_response_payload_fails_on_short_read() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient {
        stream: client_stream,
    };

    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 1, 10);
    let encoded = header.encode()?;
    server_stream.write_all(&encoded)?;
    server_stream.write_all(b"abc")?;
    server_stream.flush()?;
    drop(server_stream);

    let received_header = client.recv_response_header_bounded(crate::MaxPayloadBytes::DEFAULT)?;
    let result =
        client.recv_response_payload_bounded(&received_header, crate::MaxPayloadBytes::DEFAULT);
    let Err(IpcClientError::FrameError { source }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected FrameError, got {:?}",
            result
        )));
    };
    proptest::prop_assert_eq!(source, crate::IpcError::PayloadDecodeFailed);
    Ok(())
}

#[test]
fn send_command_fails_with_io_error_on_broken_pipe() -> proptest::test_runner::TestCaseResult {
    let (client_stream, server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient {
        stream: client_stream,
    };
    drop(server_stream);

    let payload = crate::IpcPayload::Health;
    let result = client.send_command(crate::IpcCommand::Health, 1, &payload);
    let Err(IpcClientError::IoError { source }) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected IoError, got {:?}",
            result
        )));
    };
    proptest::prop_assert_eq!(source.kind(), std::io::ErrorKind::BrokenPipe);
    Ok(())
}

#[test]
fn recv_response_fails_when_header_decode_fails() -> proptest::test_runner::TestCaseResult {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient {
        stream: client_stream,
    };

    let mut bad_header = [0u8; crate::IPC_HEADER_LEN];
    bad_header[..4].copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
    server_stream.write_all(&bad_header)?;
    server_stream.flush()?;

    let result = client.recv_response(crate::MaxPayloadBytes::DEFAULT);
    let err = result.err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("expected invalid header to be rejected")
    })?;
    let msg = err.to_string();
    proptest::prop_assert!(
        msg.contains("frame error"),
        "expected frame error, got {msg}"
    );
    Ok(())
}

#[test]
fn send_command_writes_bytes_to_server_accepted_stream() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("client");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = IpcClient::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;
    proptest::prop_assert_eq!(server.client_count(), 1);

    let payload = crate::IpcPayload::Health;
    let encoded_payload = postcard::to_allocvec(&payload)?;
    client.send_command(crate::IpcCommand::Health, 1, &payload)?;

    let server_stream = server
        .client_stream_mut(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    let mut total_read = 0usize;
    for _ in 0..100_000 {
        match server_stream.read(
            buf.get_mut(total_read..)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("read overflow"))?,
        ) {
            Ok(0) => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "unexpected EOF reading from server stream",
                ));
            }
            Ok(n) => {
                total_read += n;
                if total_read >= crate::IPC_HEADER_LEN {
                    break;
                }
                continue;
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::hint::spin_loop();
                continue;
            }
            Err(e) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "read error from server stream: {e}"
                )));
            }
        }
    }
    proptest::prop_assert_eq!(total_read, crate::IPC_HEADER_LEN);

    let header =
        crate::IpcFrameHeader::decode(buf.as_slice().try_into()?, crate::MaxPayloadBytes::DEFAULT)?;
    proptest::prop_assert_eq!(header.command, crate::IpcCommand::Health);
    proptest::prop_assert_eq!(header.correlation, 1);
    proptest::prop_assert_eq!(header.payload_len, u32::try_from(encoded_payload.len())?);

    let mut payload_buf = vec![0u8; encoded_payload.len()];
    total_read = 0;
    for _ in 0..100_000 {
        match server_stream.read(
            payload_buf
                .get_mut(total_read..)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("read overflow"))?,
        ) {
            Ok(0) => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "unexpected EOF reading payload from server stream",
                ));
            }
            Ok(n) => {
                total_read += n;
                if total_read >= encoded_payload.len() {
                    break;
                }
                continue;
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::hint::spin_loop();
                continue;
            }
            Err(e) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "read error from server stream payload: {e}"
                )));
            }
        }
    }
    proptest::prop_assert_eq!(payload_buf, encoded_payload);
    Ok(())
}

#[test]
fn send_raw_rejects_payload_exceeding_default_max() -> proptest::test_runner::TestCaseResult {
    let (client_stream, _server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient {
        stream: client_stream,
    };
    client.stream.set_nonblocking(true)?;
    let limit = crate::MaxPayloadBytes::DEFAULT.get();
    let oversized = vec![0u8; limit.saturating_add(1)];
    let result = client.send_raw(crate::IpcCommand::Health, 1, &oversized);
    proptest::prop_assert!(
        matches!(
            result,
            Err(IpcClientError::FrameError {
                source: crate::IpcError::PayloadTooLarge { actual, limit: err_limit }
            }) if actual == oversized.len() && err_limit == limit
        ),
        "send_raw must reject payloads larger than MaxPayloadBytes::DEFAULT"
    );
    Ok(())
}

#[test]
fn recv_response_rejects_trailing_bytes_after_valid_response()
-> proptest::test_runner::TestCaseResult {
    let (stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient { stream };
    let mut payload = postcard::to_allocvec(&IpcResponse::Healthy)?;
    payload.push(0xFF);
    let payload_len = u32::try_from(payload.len())?;
    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 5, payload_len);
    server_stream.write_all(&header.encode()?)?;
    server_stream.write_all(&payload)?;
    server_stream.flush()?;

    let result = client.recv_response(crate::MaxPayloadBytes::DEFAULT);
    proptest::prop_assert!(
        matches!(
            result,
            Err(IpcClientError::FrameError {
                source: crate::IpcError::ResponseDecodeFailed
            })
        ),
        "trailing garbage bytes after a valid response must be rejected"
    );
    Ok(())
}

#[test]
fn recv_response_header_bounded_enforces_explicit_limit() -> proptest::test_runner::TestCaseResult {
    let (stream, mut server_stream) = std::os::unix::net::UnixStream::pair()?;
    let mut client = IpcClient { stream };
    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 12, 64);
    server_stream.write_all(&header.encode()?)?;
    server_stream.flush()?;

    let limit = crate::MaxPayloadBytes::new(NonZeroUsize::MIN);
    let result = client.recv_response_header_bounded(limit);
    proptest::prop_assert!(
        matches!(
            result,
            Err(IpcClientError::FrameError {
                source: crate::IpcError::PayloadTooLarge {
                    actual: 64,
                    limit: 1
                }
            })
        ),
        "recv_response_header_bounded must reject headers exceeding explicit max_payload"
    );
    Ok(())
}

#[test]
fn connect_sets_default_io_timeouts_and_recv_times_out_on_stalled_peer()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("client");
    let _cleanup = CleanupPath(&path);
    let _server = IpcServer::bind(&path)?;
    let mut client = IpcClient::connect(&path)?;
    proptest::prop_assert_eq!(
        client.stream.read_timeout()?,
        Some(IpcClient::DEFAULT_IO_TIMEOUT)
    );
    proptest::prop_assert_eq!(
        client.stream.write_timeout()?,
        Some(IpcClient::DEFAULT_IO_TIMEOUT)
    );
    client.set_read_timeout(Some(Duration::from_millis(25)))?;
    client.set_write_timeout(Some(Duration::from_millis(25)))?;
    let result = client.recv_response(crate::MaxPayloadBytes::DEFAULT);
    proptest::prop_assert!(
        matches!(
            result,
            Err(IpcClientError::FrameError {
                source: crate::IpcError::HeaderDecodeFailed
            })
        ),
        "stalled server must trigger read timeout error instead of blocking indefinitely"
    );
    Ok(())
}
