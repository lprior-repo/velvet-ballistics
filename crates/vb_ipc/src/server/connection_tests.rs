//! What one connection, or a crowd of them, may cost everybody else.
use super::{Check, Clock, Reactor, healthy_once};
use crate::server::{IpcResponse, TEST_NOW};
use crate::{IpcCommand, IpcFrameHeader, encode_frame, read_frame_header, read_frame_payload};
use proptest::test_runner::TestCaseError;
use proptest::{prop_assert, prop_assert_eq};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const TABLE: usize = 256;

fn reactor() -> Check<Reactor> {
    let mut reactor = Reactor::new()?;
    reactor.server.set_idle_timeout(Duration::from_secs(60));
    Ok(reactor)
}

fn dial(reactor: &Reactor) -> Check<UnixStream> {
    let peer = UnixStream::connect(&reactor.server.socket_path)?;
    peer.set_nonblocking(true)?;
    Ok(peer)
}

fn asking(reactor: &Reactor, correlation: u64) -> Check<UnixStream> {
    let mut peer = dial(reactor)?;
    peer.write_all(&encode_frame(IpcCommand::Health, 0, correlation, &[])?)?;
    Ok(peer)
}

fn closed(peer: &mut UnixStream) -> Check<bool> {
    match peer.read(&mut [0; 1]) {
        Ok(count) => Ok(count == 0),
        Err(error) if error.kind() == ErrorKind::WouldBlock => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[test]
fn a_frame_sent_one_byte_at_a_time_ends_at_its_own_deadline() -> Check {
    TEST_NOW.with(|slot| {
        let clock = Clock::start(slot);
        let mut reactor = Reactor::new()?;
        let mut slow = reactor.connect(1)?;
        let frame = IpcFrameHeader::new(IpcCommand::Health, 0, 5, 0).encode()?;
        for (sent, at) in frame.chunks(1).zip([3, 8, 12]) {
            clock.advance_to(at)?;
            slow.write_all(sent)?;
            reactor.poll_now()?;
            prop_assert_eq!(reactor.server.client_count(), 1);
        }
        clock.advance_to(13)?;
        reactor.poll_now()?;
        prop_assert_eq!(reactor.server.client_count(), 0);
        prop_assert!(closed(&mut slow)?);
        Ok(())
    })
}

#[test]
fn a_newcomer_takes_the_place_of_the_connection_idle_longest() -> Check {
    let mut reactor = reactor()?;
    let mut silent = Vec::new();
    for _ in 0..TABLE {
        silent.push(dial(&reactor)?);
        reactor.poll_now()?;
    }
    let mut newcomer = asking(&reactor, 7)?;
    reactor.poll_now()?;
    healthy_once(&mut newcomer, 7)?;
    prop_assert_eq!(reactor.server.client_count(), TABLE);
    prop_assert_eq!(reactor.server.rejected_clients(), 0);
    for (index, peer) in silent.iter_mut().enumerate() {
        prop_assert_eq!(closed(peer)?, index == 0, "peer {}", index);
    }
    Ok(())
}

#[test]
fn nobody_is_displaced_before_their_request_was_answered() -> Check {
    let mut reactor = reactor()?;
    let mut silent = Vec::new();
    for _ in 0..TABLE {
        silent.push(dial(&reactor)?);
    }
    reactor.poll_now()?;
    let first = silent
        .first_mut()
        .ok_or_else(|| TestCaseError::fail("peer"))?;
    first.write_all(&encode_frame(IpcCommand::Health, 0, 1000, &[])?)?;
    let mut crowd = Vec::new();
    for correlation in 0..600 {
        crowd.push((correlation, asking(&reactor, correlation)?));
    }
    for _ in 0..4 {
        reactor.poll_now()?;
    }
    for (correlation, peer) in crowd
        .iter_mut()
        .map(|(correlation, peer)| (*correlation, peer))
        .chain([(1000, first)])
    {
        let header = read_frame_header(peer)?;
        prop_assert_eq!(header.correlation, correlation);
        let payload = read_frame_payload(peer, &header)?;
        prop_assert_eq!(postcard::from_bytes(&payload), Ok(IpcResponse::Healthy));
    }
    Ok(())
}

/// Linux announces a waiting connection once. After a failed accept nothing
/// else brings the server back to the ones already in line.
#[test]
fn everyone_in_line_is_served_after_a_failed_accept() -> Check {
    let mut reactor = reactor()?;
    let mut line = Vec::new();
    for correlation in 0..260 {
        line.push((correlation, asking(&reactor, correlation)?));
    }
    reactor.server.wait_for_events(Some(Duration::ZERO))?;
    reactor.server.record_events();
    let no_descriptor = std::io::Error::from_raw_os_error(24);
    prop_assert!(!reactor.server.accept_step(Err(no_descriptor), false, 1)?);
    prop_assert!(
        reactor.server.accept_deferred,
        "failed accept must defer the next admission turn"
    );
    prop_assert!(reactor.server.take_client_error().is_some());
    for _ in 0..4 {
        reactor.poll_now()?;
    }
    for (correlation, peer) in &mut line {
        healthy_reply(peer, *correlation)?;
    }
    Ok(())
}

fn healthy_reply(peer: &mut UnixStream, correlation: u64) -> Check {
    let header = read_frame_header(peer)
        .map_err(|error| TestCaseError::fail(format!("client {correlation}: {error}")))?;
    prop_assert_eq!(
        (header.command, header.correlation),
        (IpcCommand::Health, correlation)
    );
    Ok(())
}

#[test]
fn a_hang_up_during_shutdown_does_not_make_the_server_spin() -> Check {
    let mut reactor = reactor()?;
    let receiving = dial(&reactor)?;
    reactor.poll_now()?;
    let leaving = dial(&reactor)?;
    reactor.poll_now()?;
    reactor.server.shutdown_requested = true;
    let client = reactor
        .server
        .clients
        .get_mut(&1)
        .ok_or_else(|| TestCaseError::fail("client"))?;
    client.write_buffer = vec![0; 4 * 1024 * 1024];
    client.write_ready = true;
    for _ in 0..8 {
        reactor.poll_now()?;
    }
    drop(leaving);
    let started = Instant::now();
    for _ in 0..5 {
        reactor
            .server
            .poll_once(&mut reactor.runtime, Some(Duration::from_millis(20)))?;
    }
    prop_assert!(
        started.elapsed() >= Duration::from_millis(60),
        "five waits of 20 ms took {:?}",
        started.elapsed()
    );
    drop(receiving);
    Ok(())
}

#[test]
fn a_refused_frame_is_answered_by_name() -> Check {
    let mut reactor = reactor()?;
    let mut peer = dial(&reactor)?;
    let oversize = IpcFrameHeader::new(IpcCommand::ListEvents, 0, 77, u32::MAX).encode()?;
    peer.write_all(&encode_frame(IpcCommand::Health, 0, 76, &[])?)?;
    peer.write_all(&oversize)?;
    reactor.poll_now()?;
    healthy_reply_and_payload(&mut peer, 76)?;
    reactor.poll_now()?;
    let header = read_frame_header(&mut peer)?;
    prop_assert_eq!(
        (header.command, header.correlation),
        (IpcCommand::ListEvents, 77)
    );
    let payload = read_frame_payload(&mut peer, &header)?;
    let refused = matches!(
        postcard::from_bytes(&payload)?,
        IpcResponse::FrameError { .. }
    );
    prop_assert!(refused);
    prop_assert!(closed(&mut peer)?);
    Ok(())
}

fn healthy_reply_and_payload(peer: &mut UnixStream, correlation: u64) -> Check {
    healthy_reply(peer, correlation)?;
    let body = postcard::to_allocvec(&IpcResponse::Healthy)?;
    let mut payload = vec![0; body.len()];
    peer.read_exact(&mut payload)?;
    prop_assert_eq!(payload, body);
    Ok(())
}

#[test]
fn a_frame_of_another_version_is_answered_without_a_name() -> Check {
    let mut reactor = reactor()?;
    let mut peer = dial(&reactor)?;
    let mut frame = IpcFrameHeader::new(IpcCommand::ListEvents, 0, 77, 0).encode()?;
    let version = frame
        .get_mut(4..6)
        .ok_or_else(|| TestCaseError::fail("version bytes"))?;
    version.copy_from_slice(&u16::MAX.to_le_bytes());
    peer.write_all(&frame)?;
    reactor.poll_now()?;
    let header = read_frame_header(&mut peer)?;
    prop_assert_eq!(
        (header.command, header.correlation),
        (IpcCommand::Health, 0)
    );
    no_reply_after(&mut peer, &header)
}

fn no_reply_after(peer: &mut UnixStream, header: &IpcFrameHeader) -> Check {
    read_frame_payload(peer, header)?;
    prop_assert!(closed(peer)?);
    Ok(())
}

/// Only the child runs under a small descriptor limit. No other test can free
/// a descriptor between the failing accept and the recovery turn.
#[cfg(target_os = "linux")]
#[test]
fn queued_health_survives_descriptor_exhaustion() -> Check {
    const CHILD: &str = "VB_IPC_LIMITED_CHILD";
    if std::env::var_os(CHILD).is_some() {
        return recover_queued_health();
    }
    let unnamed = || TestCaseError::fail("unnamed test");
    let output = std::process::Command::new("sh")
        .args(["-c", "ulimit -n 64 && exec \"$0\" --exact \"$1\""])
        .arg(std::env::current_exe()?)
        .arg(std::thread::current().name().ok_or_else(unnamed)?)
        .env(CHILD, "1")
        .output()?;
    let report = String::from_utf8_lossy(&output.stdout);
    prop_assert!(
        output.status.success() && report.contains("1 passed"),
        "{} {}",
        report,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[cfg(target_os = "linux")]
fn recover_queued_health() -> Check {
    let mut reactor = reactor()?;
    let mut peer = asking(&reactor, 181)?;
    let mut held = Vec::new();
    for _ in 0..64 {
        match std::fs::File::open("/dev/null") {
            Ok(file) => held.push(file),
            Err(error) if error.raw_os_error() == Some(24) => break,
            Err(error) => return Err(error.into()),
        }
    }
    reactor
        .server
        .poll_once(&mut reactor.runtime, Some(Duration::ZERO))?;
    let failure = reactor.server.take_client_error();
    drop(held);
    prop_assert!(
        matches!(failure, Some(crate::server::IpcServerError::AcceptFailed { source }) if source.raw_os_error() == Some(24)),
        "expected EMFILE from accept"
    );
    for _ in 0..4 {
        reactor.poll_now()?;
    }
    let header = read_frame_header(&mut peer)?;
    prop_assert_eq!(
        (header.command, header.correlation),
        (IpcCommand::Health, 181)
    );
    let payload = read_frame_payload(&mut peer, &header)?;
    prop_assert_eq!(postcard::from_bytes(&payload), Ok(IpcResponse::Healthy));
    Ok(())
}
