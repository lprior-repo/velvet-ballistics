use super::{IpcResponse, IpcServer};
use crate::tests::temp_socket_path;
use crate::{IpcCommand, IpcFrameHeader, MaxPayloadBytes};
use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::os::unix::net::UnixStream;
use std::time::Duration;
use vb_runtime::{runtime::Runtime, shard::ShardConfig};

type TestResult = Result<(), proptest::test_runner::TestCaseError>;

fn runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
}

fn health(
    correlation: u64,
    payload: usize,
) -> Result<Vec<u8>, proptest::test_runner::TestCaseError> {
    let header = IpcFrameHeader::new(IpcCommand::Health, 0, correlation, u32::try_from(payload)?);
    let mut bytes = header.encode()?.to_vec();
    bytes.resize(
        bytes
            .len()
            .checked_add(payload)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("length overflow"))?,
        0,
    );
    Ok(bytes)
}

fn poll(server: &mut IpcServer, runtime: &mut Runtime, turns: usize) -> TestResult {
    for _ in 0..turns {
        server.poll_once(runtime, Some(Duration::from_millis(1)))?;
    }
    Ok(())
}

fn response(
    client: &mut UnixStream,
) -> Result<(IpcFrameHeader, IpcResponse), proptest::test_runner::TestCaseError> {
    client.set_read_timeout(Some(Duration::from_millis(50)))?;
    let mut bytes = [0; crate::IPC_HEADER_LEN];
    client.read_exact(&mut bytes)?;
    let header = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT)?;
    let mut payload = vec![0; usize::try_from(header.payload_len)?];
    client.read_exact(&mut payload)?;
    Ok((header, postcard::from_bytes(&payload)?))
}

#[test]
fn complete_frame_larger_than_read_chunk_makes_progress() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("large");
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = runtime()?;
    let mut client = UnixStream::connect(&path)?;
    poll(&mut server, &mut runtime, 1)?;
    client.write_all(&health(7, 8192)?)?;
    poll(&mut server, &mut runtime, 20)?;
    let (header, payload) = response(&mut client)?;
    proptest::prop_assert_eq!(header.correlation, 7);
    proptest::prop_assert_eq!(payload, IpcResponse::Healthy);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn listener_drains_a_preconnected_burst() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("burst");
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = runtime()?;
    let mut clients = Vec::new();
    for correlation in 1..=3 {
        let mut client = UnixStream::connect(&path)?;
        client.write_all(&health(correlation, 0)?)?;
        clients.push((correlation, client));
    }
    poll(&mut server, &mut runtime, 20)?;
    for (correlation, mut client) in clients {
        let (header, payload) = response(&mut client)?;
        proptest::prop_assert_eq!(
            (header.correlation, payload),
            (correlation, IpcResponse::Healthy)
        );
    }
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn overload_makes_room_for_the_extra_peer_and_other_clients_stay_usable()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("overload");
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = runtime()?;
    let mut clients = Vec::new();
    for _ in 0..256 {
        clients.push(UnixStream::connect(&path)?);
        poll(&mut server, &mut runtime, 1)?;
    }
    let mut extra = UnixStream::connect(&path)?;
    extra.write_all(&health(89, 0)?)?;
    poll(&mut server, &mut runtime, 2)?;
    proptest::prop_assert_eq!(response(&mut extra)?.1, IpcResponse::Healthy);
    proptest::prop_assert_eq!(server.rejected_clients(), 0);
    proptest::prop_assert_eq!(server.displaced_clients(), 1);
    let [idlest, second, ..] = clients.as_mut_slice() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "missing clients",
        ));
    };
    idlest.set_read_timeout(Some(Duration::from_millis(50)))?;
    proptest::prop_assert_eq!(idlest.read(&mut [0; 1])?, 0);
    second.write_all(&health(90, 0)?)?;
    poll(&mut server, &mut runtime, 2)?;
    proptest::prop_assert_eq!(response(second)?.1, IpcResponse::Healthy);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn pending_response_cannot_be_replaced() -> proptest::test_runner::TestCaseResult {
    let (writer, _reader) = UnixStream::pair()?;
    writer.set_nonblocking(true)?;
    let mut writer = mio::net::UnixStream::from_std(writer);
    let poll = mio::Poll::new()?;
    poll.registry()
        .register(&mut writer, mio::Token(1), mio::Interest::READABLE)?;
    let filler = vec![0; 65_536];
    let mut blocked = false;
    for _ in 0..512 {
        match writer.write(&filler) {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                blocked = true;
                break;
            }
            Err(e) => return Err(e.into()),
        }
    }
    proptest::prop_assert!(blocked, "test must establish actual socket backpressure");
    let mut bytes = Vec::new();
    let first = IpcFrameHeader::new(IpcCommand::Health, 0, 11, 0);
    super::send_response(
        &mut writer,
        &mut bytes,
        poll.registry(),
        mio::Token(1),
        &first,
        &IpcResponse::Healthy,
    )?;
    let preserved = bytes.clone();
    let second = IpcFrameHeader::new(IpcCommand::Health, 0, 22, 0);
    let result = super::send_response(
        &mut writer,
        &mut bytes,
        poll.registry(),
        mio::Token(1),
        &second,
        &IpcResponse::Healthy,
    );
    proptest::prop_assert_eq!(result, Err(super::IpcServerError::ResponsePending));
    proptest::prop_assert_eq!(bytes, preserved);
    Ok(())
}

#[test]
fn shutdown_poll_waits_until_pending_acknowledgement_is_written()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("shutdown_pending");
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = runtime()?;
    let mut client = UnixStream::connect(&path)?;
    client.set_read_timeout(Some(Duration::from_millis(200)))?;
    poll(&mut server, &mut runtime, 1)?;
    let connection = server
        .clients
        .get_mut(&1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing accepted client"))?;
    let filler = vec![0; 65_536];
    let mut filled = 0usize;
    let mut blocked = false;
    for _ in 0..512 {
        match connection.stream.write(&filler) {
            Ok(count) => {
                filled = filled
                    .checked_add(count)
                    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("length overflow"))?
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                blocked = true;
                break;
            }
            Err(error) => return Err(error.into()),
        }
    }
    proptest::prop_assert!(blocked, "establish real outgoing socket backpressure");
    let leaving = UnixStream::connect(&path)?;
    poll(&mut server, &mut runtime, 1)?;
    proptest::prop_assert_eq!(server.client_count(), 2);
    let shutdown = IpcFrameHeader::new(IpcCommand::Shutdown, 0, 88, 0);
    client.write_all(&shutdown.encode()?)?;
    proptest::prop_assert!(server.poll_once(&mut runtime, Some(Duration::from_millis(1)))?);
    proptest::prop_assert!(
        !server
            .clients
            .get(&1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("connection retained"))?
            .write_buffer
            .is_empty()
    );
    drop(leaving);
    for _ in 0..3 {
        proptest::prop_assert!(server.poll_once(&mut runtime, Some(Duration::from_millis(5)))?);
    }
    proptest::prop_assert_eq!(
        server.client_count(),
        1,
        "hung-up peer retained while ACK blocked"
    );
    let mut discarded = vec![0; filled];
    client.read_exact(&mut discarded)?;
    let mut stopped = false;
    for _ in 0..20 {
        if !server.poll_once(&mut runtime, Some(Duration::from_millis(1)))? {
            stopped = true;
            break;
        }
    }
    let (header, payload) = response(&mut client)?;
    proptest::prop_assert_eq!(
        (header.correlation, payload),
        (88, IpcResponse::ShuttingDown)
    );
    proptest::prop_assert!(stopped, "completed acknowledgement ends shutdown polling");
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn invalid_magic_stops_after_four_buffered_bytes() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("magic_prefix");
    let mut server = IpcServer::bind(&path)?;
    let mut runtime = runtime()?;
    let mut client = UnixStream::connect(&path)?;
    poll(&mut server, &mut runtime, 1)?;
    let mut frame = health(19, 8192)?;
    frame
        .get_mut(..4)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing magic"))?
        .copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());
    client.write_all(&frame)?;
    proptest::prop_assert!(server.handle_readable(1, &mut runtime, None)?);
    let rejected = server.clients.get(&1).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("retained for inspection before removal")
    })?;
    proptest::prop_assert_eq!(
        rejected.read_buffer.as_slice(),
        &0xDEAD_BEEF_u32.to_le_bytes()
    );
    proptest::prop_assert_eq!(rejected.write_buffer.len(), 0);
    server.remove_client(1);
    proptest::prop_assert_eq!(server.clients.len(), 0);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn stalled_idle_client_is_evicted_after_timeout() -> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("idle_evict");
    let mut server = IpcServer::bind(&path)?;
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)?;

    let mut client = UnixStream::connect(&path)?;
    client.write_all(&[0x54, 0x4C])?;
    poll(&mut server, &mut runtime, 2)?;
    proptest::prop_assert_eq!(server.client_count(), 1);

    server.set_idle_timeout(Duration::from_millis(20));
    std::thread::sleep(Duration::from_millis(35));
    server.poll_once(&mut runtime, Some(Duration::from_millis(1)))?;
    proptest::prop_assert_eq!(server.client_count(), 0);

    client.set_read_timeout(Some(Duration::from_millis(50)))?;
    proptest::prop_assert_eq!(client.read(&mut [0; 1])?, 0);
    drop(server);
    Ok(())
}

#[test]
fn bind_reclaims_stale_socket_and_preserves_active_listener()
-> proptest::test_runner::TestCaseResult {
    let path = temp_socket_path("stale_reclaim");
    {
        let _stale = std::os::unix::net::UnixListener::bind(&path)?;
    }
    proptest::prop_assert!(path.exists());

    let server = IpcServer::bind(&path)?;
    proptest::prop_assert!(
        matches!(
            IpcServer::bind(&path),
            Err(super::IpcServerError::BindFailed { .. })
        ),
        "expected BindFailed"
    );
    drop(server);
    Ok(())
}

#[test]
fn vb180_refused_shutdown_names_request_without_stopping() -> TestResult {
    for offset in [8, 10, 4] {
        let path = temp_socket_path("vb180-refused");
        let mut server = IpcServer::bind(&path)?;
        let mut runtime = runtime()?;
        let mut client = UnixStream::connect(&path)?;
        let correlation = 0xfedc_ba98_7654_3210;
        let mut request = IpcFrameHeader::new(IpcCommand::Shutdown, 0, correlation, 0).encode()?;
        *request
            .get_mut(offset)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("header"))? = 0xff;
        client.write_all(&request)?;
        poll(&mut server, &mut runtime, 3)?;
        let (header, reply) = response(&mut client)?;
        // Only v1 defines the layout. Other versions must remain anonymous.
        let expected = if offset == 4 {
            (IpcCommand::Health, 0)
        } else {
            (IpcCommand::Shutdown, correlation)
        };
        proptest::prop_assert_eq!((header.command, header.correlation), expected);
        proptest::prop_assert!(
            matches!(reply, IpcResponse::FrameError { .. }),
            "not a frame refusal"
        );
        proptest::prop_assert!(!server.shutdown_acknowledged());
        proptest::prop_assert_eq!(server.client_count(), 0);
        std::fs::remove_file(path)?;
    }
    Ok(())
}
