#![forbid(unsafe_code)]
//! IPC client tests.

use super::{IpcClient, IpcClientError, recv_response, send_command};
use crate::server::{IpcResponse, IpcServer};
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

#[test]
fn connect_ipc_rejects_nonexistent_socket() {
    let path = std::env::temp_dir().join("vb_ipc_test_nonexistent_39f2.socket");
    let result = IpcClient::connect(&path);

    assert!(
        result.is_err(),
        "connecting to a nonexistent socket must fail"
    );
    let Err(error) = result else {
        return;
    };
    let message = error.to_string();
    assert!(
        message.contains("connect failed"),
        "error message should mention connect failed, got: {message}"
    );
}

// ── Client behavior tests ──

#[test]
fn connect_ipc_returns_connect_failed_error_variant() {
    // Given: a path to a socket that does not exist
    let path = std::env::temp_dir().join("vb_ipc_test_noexist_77a3.socket");

    // When: attempting to connect
    let result = IpcClient::connect(&path);

    // Then: the error is ConnectFailed with a source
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
    // Given: a ConnectFailed error
    let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "not found");
    let error = IpcClientError::ConnectFailed { source: io_err };

    // When: displaying the error
    let message = error.to_string();

    // Then: message mentions connect failed
    assert!(
        message.contains("connect failed"),
        "expected 'connect failed' in '{message}'"
    );
}

#[test]
fn ipc_client_error_io_error_display() {
    // Given: an IoError variant
    let io_err = std::io::Error::new(std::io::ErrorKind::BrokenPipe, "broken pipe");
    let error = IpcClientError::IoError { source: io_err };

    // When: displaying the error
    let message = error.to_string();

    // Then: message mentions io error
    assert!(
        message.contains("io error"),
        "expected 'io error' in '{message}'"
    );
}

#[test]
fn ipc_client_error_frame_error_display() {
    // Given: a FrameError variant
    let ipc_err = crate::IpcError::InvalidMagic { actual: 99 };
    let error = IpcClientError::FrameError { source: ipc_err };

    // When: displaying the error
    let message = error.to_string();

    // Then: message mentions frame error
    assert!(
        message.contains("frame error"),
        "expected 'frame error' in '{message}'"
    );
}

#[test]
fn ipc_client_error_encode_failed_display() {
    // Given: an EncodeFailed variant
    let error = IpcClientError::EncodeFailed;

    // When: displaying the error
    let message = error.to_string();

    // Then: message mentions encode failed
    assert!(
        message.contains("payload encode failed"),
        "expected 'payload encode failed' in '{message}'"
    );
}

#[test]
fn send_command_returns_connect_failed_when_socket_closed() {
    // Given: a client connected to a socket that immediately closes
    // We test with a nonexistent socket path (connection fails)
    let path = std::env::temp_dir().join("vb_ipc_test_send_fail_55b1.socket");
    let client = IpcClient::connect(&path);

    // When: connection fails, no client to send with
    // Then: verify the client was not created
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
    // Given: a client connected to nothing (connection will fail)
    let path = std::env::temp_dir().join("vb_ipc_test_recv_fail_88c2.socket");
    let client = IpcClient::connect(&path);

    // When: connection fails
    // Then: no recv possible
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

// ══ Adversarial client tests ══

#[test]
fn adversarial_connect_to_directory_returns_connect_failed() {
    // Given: a path that is a directory, not a socket
    let path = std::env::temp_dir();

    // When: trying to connect
    let result = IpcClient::connect(&path);

    // Then: ConnectFailed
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
    // Given: an empty path
    let path = PathBuf::from("");

    // When: trying to connect
    let result = IpcClient::connect(&path);

    // Then: ConnectFailed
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
    // Given: a deeply nested nonexistent path
    let path = std::env::temp_dir().join("vb_ipc_noexist_a1b2/noexist_subdir/noexist.socket");

    // When: trying to connect
    let result = IpcClient::connect(&path);

    // Then: ConnectFailed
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
    // Given: all four IpcClientError variants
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

    // When: checking Display output
    // Then: each has a distinct message prefix
    assert!(connect_err.to_string().contains("connect failed"));
    assert!(io_err.to_string().contains("io error"));
    assert!(frame_err.to_string().contains("frame error"));
    assert!(encode_err.to_string().contains("payload encode failed"));
}

// ── helpers ─────────────────────────────────────────────────────────────────

fn temp_socket_path(name: &str) -> PathBuf {
    // Per-test uniqueness is guaranteed by the process id (parallel cargo
    // test workers) and a static monotonic counter (successive invocations
    // within the same process). The previous test run's stale socket, if
    // any, is removed by `IpcServer::bind` via `remove_file`.
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir();
    let name = name.chars().take(8).collect::<String>();
    dir.join(format!("vb_client_{name}_{pid}_{counter:04x}.sock"))
}

struct CleanupPath<'a>(&'a std::path::Path);
impl Drop for CleanupPath<'_> {
    fn drop(&mut self) {
        if let Err(_cleanup_error) = std::fs::remove_file(self.0) {}
    }
}

fn make_runtime() -> Runtime {
    let mut config = ShardConfig::default();
    config.policy = vb_core::policy::RuntimePolicy::Relaxed;
    Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
        .expect("valid test configuration")
}

// ── success path tests ──────────────────────────────────────────────────────

#[test]
fn send_command_with_valid_payload_succeeds() {
    let path = temp_socket_path("send_command_ok");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path).unwrap();
    let mut runtime = make_runtime();
    let mut client = IpcClient::connect(&path).unwrap();

    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();
    let payload = crate::IpcPayload::Health;
    client
        .send_command(crate::IpcCommand::Health, 1, &payload)
        .unwrap();
    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();

    let (header, response) = client
        .recv_response(crate::MaxPayloadBytes::DEFAULT)
        .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 1);
    assert_eq!(response, IpcResponse::Healthy);
}

#[test]
fn send_raw_sends_bytes_correctly() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    server_stream
        .set_read_timeout(Some(std::time::Duration::from_millis(100)))
        .unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };
    let payload = b"hello raw";
    client
        .send_raw(crate::IpcCommand::Health, 42, payload)
        .unwrap();

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN + payload.len()];
    server_stream
        .read_exact(&mut buf)
        .expect("send_raw should write bytes to the stream");

    let header = crate::IpcFrameHeader::decode(
        &buf[..crate::IPC_HEADER_LEN].try_into().unwrap(),
        crate::MaxPayloadBytes::DEFAULT,
    )
    .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 42);
    assert_eq!(header.payload_len, payload.len() as u32);
    assert_eq!(&buf[crate::IPC_HEADER_LEN..], payload.as_slice());
}

#[test]
fn recv_response_header_reads_valid_header() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };

    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 7, 0);
    let encoded = header.encode().unwrap();
    server_stream.write_all(&encoded).unwrap();
    server_stream.flush().unwrap();

    let received = client.recv_response_header().unwrap();
    assert_eq!(received.command, crate::IpcCommand::Health);
    assert_eq!(received.correlation, 7);
    assert_eq!(received.payload_len, 0);
}

#[test]
fn recv_response_payload_reads_matching_payload() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };

    let payload = b"payload data";
    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 1, payload.len() as u32);
    let encoded = header.encode().unwrap();
    server_stream.write_all(&encoded).unwrap();
    server_stream.write_all(payload).unwrap();
    server_stream.flush().unwrap();

    let received_header = client.recv_response_header().unwrap();
    let received_payload = client.recv_response_payload(&received_header).unwrap();
    assert_eq!(received_payload, payload);
}

#[test]
fn recv_response_returns_full_frame() {
    let path = temp_socket_path("recv_response_full");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path).unwrap();
    let mut runtime = make_runtime();
    let mut client = IpcClient::connect(&path).unwrap();

    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();
    client.health(99).unwrap();
    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();

    let (header, response) = client
        .recv_response(crate::MaxPayloadBytes::DEFAULT)
        .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 99);
    assert_eq!(response, IpcResponse::Healthy);
}

#[test]
fn health_sends_command_and_receives_healthy() {
    let path = temp_socket_path("health_roundtrip");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path).unwrap();
    let mut runtime = make_runtime();
    let mut client = IpcClient::connect(&path).unwrap();

    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();
    client.health(101).unwrap();
    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();

    let (header, response) = client
        .recv_response(crate::MaxPayloadBytes::DEFAULT)
        .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 101);
    assert_eq!(response, IpcResponse::Healthy);
}

#[test]
fn shutdown_sends_shutdown_command() {
    let path = temp_socket_path("shutdown_cmd");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path).unwrap();
    let mut runtime = make_runtime();
    let mut client = IpcClient::connect(&path).unwrap();

    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();
    client.shutdown(202).unwrap();
    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();

    let (header, response) = client
        .recv_response(crate::MaxPayloadBytes::DEFAULT)
        .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Shutdown);
    assert_eq!(header.correlation, 202);
    assert_eq!(response, IpcResponse::ShuttingDown);
}

#[test]
fn send_command_writes_bytes_to_stream() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    server_stream
        .set_read_timeout(Some(std::time::Duration::from_millis(100)))
        .unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };
    let payload = crate::IpcPayload::Health;
    client
        .send_command(crate::IpcCommand::Health, 77, &payload)
        .unwrap();

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    server_stream
        .read_exact(&mut buf)
        .expect("send_command should write header bytes");
    let header =
        crate::IpcFrameHeader::decode(&buf.try_into().unwrap(), crate::MaxPayloadBytes::DEFAULT)
            .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 77);
}

#[test]
fn health_writes_bytes_to_stream() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    server_stream
        .set_read_timeout(Some(std::time::Duration::from_millis(100)))
        .unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };
    client.health(88).unwrap();

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    server_stream
        .read_exact(&mut buf)
        .expect("health should write header bytes");
    let header =
        crate::IpcFrameHeader::decode(&buf.try_into().unwrap(), crate::MaxPayloadBytes::DEFAULT)
            .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 88);
}

#[test]
fn shutdown_writes_bytes_to_stream() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    server_stream
        .set_read_timeout(Some(std::time::Duration::from_millis(100)))
        .unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };
    client.shutdown(99).unwrap();

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    server_stream
        .read_exact(&mut buf)
        .expect("shutdown should write header bytes");
    let header =
        crate::IpcFrameHeader::decode(&buf.try_into().unwrap(), crate::MaxPayloadBytes::DEFAULT)
            .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Shutdown);
    assert_eq!(header.correlation, 99);
}

// ── failure path tests ──────────────────────────────────────────────────────

#[test]
fn recv_response_header_fails_with_frame_error_on_bad_magic() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };

    let mut bad_header = [0u8; crate::IPC_HEADER_LEN];
    bad_header[..4].copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
    server_stream.write_all(&bad_header).unwrap();
    server_stream.flush().unwrap();

    let result = client.recv_response_header();
    let err = result.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("frame error"),
        "expected frame error, got {msg}"
    );
}

#[test]
fn recv_response_payload_fails_on_short_read() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };

    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 1, 10);
    let encoded = header.encode().unwrap();
    server_stream.write_all(&encoded).unwrap();
    server_stream.write_all(b"abc").unwrap();
    server_stream.flush().unwrap();
    drop(server_stream);

    let received_header = client.recv_response_header().unwrap();
    let result = client.recv_response_payload(&received_header);
    let Err(IpcClientError::FrameError { source }) = result else {
        panic!("expected FrameError, got {:?}", result);
    };
    assert_eq!(source, crate::IpcError::PayloadDecodeFailed);
}

#[test]
fn send_command_fails_with_io_error_on_broken_pipe() {
    let (client_stream, server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };
    drop(server_stream);

    let payload = crate::IpcPayload::Health;
    let result = client.send_command(crate::IpcCommand::Health, 1, &payload);
    let Err(IpcClientError::IoError { source }) = result else {
        panic!("expected IoError, got {:?}", result);
    };
    assert_eq!(source.kind(), std::io::ErrorKind::BrokenPipe);
}

#[test]
fn recv_response_fails_when_header_decode_fails() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };

    let mut bad_header = [0u8; crate::IPC_HEADER_LEN];
    bad_header[..4].copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
    server_stream.write_all(&bad_header).unwrap();
    server_stream.flush().unwrap();

    let result = client.recv_response(crate::MaxPayloadBytes::DEFAULT);
    let err = result.unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("frame error"),
        "expected frame error, got {msg}"
    );
}

#[test]
fn top_level_send_command_delegates_and_writes_bytes() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    server_stream
        .set_read_timeout(Some(std::time::Duration::from_millis(100)))
        .unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };
    let payload = crate::IpcPayload::Health;
    send_command(&mut client, crate::IpcCommand::Health, 55, &payload).unwrap();

    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    server_stream
        .read_exact(&mut buf)
        .expect("top-level send_command should write bytes");
    let header =
        crate::IpcFrameHeader::decode(&buf.try_into().unwrap(), crate::MaxPayloadBytes::DEFAULT)
            .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 55);
}

#[test]
fn top_level_recv_response_delegates_and_decodes() {
    let (client_stream, mut server_stream) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut client = IpcClient {
        stream: client_stream,
    };

    let response = crate::server::IpcResponse::Healthy;
    let payload = postcard::to_allocvec(&response).unwrap();
    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 1, payload.len() as u32);
    server_stream.write_all(&header.encode().unwrap()).unwrap();
    server_stream.write_all(&payload).unwrap();
    server_stream.flush().unwrap();

    let (received_header, received_response) =
        recv_response(&mut client, crate::MaxPayloadBytes::DEFAULT).unwrap();
    assert_eq!(received_header.command, crate::IpcCommand::Health);
    assert_eq!(received_response, crate::server::IpcResponse::Healthy);
}

#[test]
fn send_command_writes_bytes_to_server_accepted_stream() {
    let path = temp_socket_path("send_command_server");
    let _cleanup = CleanupPath(&path);
    let mut server = IpcServer::bind(&path).unwrap();
    let mut runtime = make_runtime();
    let mut client = IpcClient::connect(&path).unwrap();

    server
        .poll_once(&mut runtime, Some(Duration::from_millis(100)))
        .unwrap();
    assert_eq!(server.client_count(), 1);

    let payload = crate::IpcPayload::Health;
    let encoded_payload = postcard::to_allocvec(&payload).unwrap();
    client
        .send_command(crate::IpcCommand::Health, 1, &payload)
        .unwrap();

    let server_stream = server.client_stream_mut(1).unwrap();
    let mut buf = vec![0u8; crate::IPC_HEADER_LEN];
    let mut total_read = 0usize;
    for _ in 0..100_000 {
        match server_stream.read(&mut buf[total_read..]) {
            Ok(0) => panic!("unexpected EOF reading from server stream"),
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
            Err(e) => panic!("read error from server stream: {e}"),
        }
    }
    assert_eq!(total_read, crate::IPC_HEADER_LEN);

    let header =
        crate::IpcFrameHeader::decode(&buf.try_into().unwrap(), crate::MaxPayloadBytes::DEFAULT)
            .unwrap();
    assert_eq!(header.command, crate::IpcCommand::Health);
    assert_eq!(header.correlation, 1);
    assert_eq!(header.payload_len, encoded_payload.len() as u32);

    let mut payload_buf = vec![0u8; encoded_payload.len()];
    total_read = 0;
    for _ in 0..100_000 {
        match server_stream.read(&mut payload_buf[total_read..]) {
            Ok(0) => panic!("unexpected EOF reading payload from server stream"),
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
            Err(e) => panic!("read error from server stream payload: {e}"),
        }
    }
    assert_eq!(payload_buf, encoded_payload);
}

/// vb-vbdhm: `send_raw` enforces the default payload bound before writing.
#[test]
fn send_raw_rejects_payload_exceeding_default_max() {
    let pair = std::os::unix::net::UnixStream::pair();
    assert!(pair.is_ok(), "UnixStream::pair should succeed");
    let Ok((client_stream, _server_stream)) = pair else {
        return;
    };
    let mut client = IpcClient {
        stream: client_stream,
    };
    let limit = crate::MaxPayloadBytes::DEFAULT.get();
    let oversized = vec![0u8; limit.saturating_add(1)];
    let result = client.send_raw(crate::IpcCommand::Health, 1, &oversized);
    assert!(
        matches!(
            result,
            Err(IpcClientError::FrameError {
                source: crate::IpcError::PayloadTooLarge { actual, limit: err_limit }
            }) if actual == oversized.len() && err_limit == limit
        ),
        "send_raw must reject payloads larger than MaxPayloadBytes::DEFAULT"
    );
}

/// vb-vbdhm: trailing bytes after a valid response payload are rejected
/// instead of being silently dropped.
#[test]
fn recv_response_rejects_trailing_bytes_after_valid_response() {
    let pair = std::os::unix::net::UnixStream::pair();
    assert!(pair.is_ok(), "UnixStream::pair should succeed");
    let Ok((client_stream, mut server_stream)) = pair else {
        return;
    };
    let mut client = IpcClient {
        stream: client_stream,
    };
    let encoded = postcard::to_allocvec(&IpcResponse::Healthy);
    assert!(encoded.is_ok(), "encoding Healthy should succeed");
    let Ok(mut payload) = encoded else {
        return;
    };
    payload.push(0xFF);
    let Ok(payload_len) = u32::try_from(payload.len()) else {
        return;
    };
    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 5, payload_len);
    let header_bytes = header.encode();
    assert!(header_bytes.is_ok(), "encoding header should succeed");
    let Ok(header_bytes) = header_bytes else {
        return;
    };
    assert!(server_stream.write_all(&header_bytes).is_ok());
    assert!(server_stream.write_all(&payload).is_ok());
    assert!(server_stream.flush().is_ok());

    let result = client.recv_response(crate::MaxPayloadBytes::DEFAULT);
    assert!(
        matches!(
            result,
            Err(IpcClientError::FrameError {
                source: crate::IpcError::ResponseDecodeFailed
            })
        ),
        "trailing garbage bytes after a valid response must be rejected"
    );
}

/// vb-vbdhm: `recv_response_header_bounded` enforces an explicit payload
/// limit against the declared header length.
#[test]
fn recv_response_header_bounded_enforces_explicit_limit() {
    let pair = std::os::unix::net::UnixStream::pair();
    assert!(pair.is_ok(), "UnixStream::pair should succeed");
    let Ok((client_stream, mut server_stream)) = pair else {
        return;
    };
    let mut client = IpcClient {
        stream: client_stream,
    };
    let header = crate::IpcFrameHeader::new(crate::IpcCommand::Health, 0, 12, 64);
    let header_bytes = header.encode();
    assert!(header_bytes.is_ok());
    let Ok(header_bytes) = header_bytes else {
        return;
    };
    assert!(server_stream.write_all(&header_bytes).is_ok());
    assert!(server_stream.flush().is_ok());

    let limit = crate::MaxPayloadBytes::new(NonZeroUsize::MIN);
    let result = client.recv_response_header_bounded(limit);
    assert!(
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
}

/// vb-vbdhm: connected clients carry bounded default I/O timeouts and a
/// stalled peer surfaces as a frame error instead of blocking forever.
#[test]
fn connect_sets_default_io_timeouts_and_recv_times_out_on_stalled_peer() {
    let path = temp_socket_path("io_timeout");
    let _cleanup = CleanupPath(&path);
    let server = IpcServer::bind(&path);
    assert!(server.is_ok(), "server bind should succeed");
    let Ok(_server) = server else {
        return;
    };
    let client = IpcClient::connect(&path);
    assert!(client.is_ok(), "client connect should succeed");
    let Ok(mut client) = client else {
        return;
    };
    assert_eq!(
        client.stream.read_timeout().ok().flatten(),
        Some(IpcClient::DEFAULT_IO_TIMEOUT)
    );
    assert_eq!(
        client.stream.write_timeout().ok().flatten(),
        Some(IpcClient::DEFAULT_IO_TIMEOUT)
    );
    assert!(
        client
            .set_read_timeout(Some(Duration::from_millis(25)))
            .is_ok()
    );
    assert!(
        client
            .set_write_timeout(Some(Duration::from_millis(25)))
            .is_ok()
    );
    let result = client.recv_response(crate::MaxPayloadBytes::DEFAULT);
    assert!(
        matches!(
            result,
            Err(IpcClientError::FrameError {
                source: crate::IpcError::HeaderDecodeFailed
            })
        ),
        "stalled server must trigger read timeout error instead of blocking indefinitely"
    );
}
