use super::{IpcCommand, MaxPayloadBytes, Reply, START_LIMIT, Server, TestResult, until};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

fn queue_unread_replies(slow: &mut UnixStream) -> TestResult<Vec<u8>> {
    let mut expected = Vec::new();
    let healthy = postcard::to_allocvec(&Reply::Healthy)?;
    for id in 1..=16 {
        slow.write_all(&vb_ipc::encode_frame(IpcCommand::Health, 0, id, &[])?)?;
        expected.extend(vb_ipc::encode_frame(IpcCommand::Health, 0, id, &healthy)?);
    }
    // Observe queued bytes without consuming them. A successful write alone
    // would not prove that the server had handled even one slow-peer request.
    let bytes = u64::try_from(expected.len())?;
    until(|| Ok((rustix::io::ioctl_fionread(&*slow)? >= bytes).then_some(())))?;
    Ok(expected)
}

#[test]
fn healthy_peer_shuts_down_while_slow_reader_holds_unread_replies() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut server = Server::start(dir.path(), "slow")?;
    let mut slow = UnixStream::connect(&server.socket)?;
    slow.set_write_timeout(Some(START_LIMIT))?;
    let expected = queue_unread_replies(&mut slow)?;

    let mut peer = server.client()?;
    peer.health(41)?;
    let (header, reply) = peer.recv_response(MaxPayloadBytes::DEFAULT)?;
    check_assert_eq!(
        (header.command, header.correlation, reply),
        (IpcCommand::Health, 41, Reply::Healthy)
    );
    peer.shutdown(42)?;
    let (header, reply) = peer.recv_response(MaxPayloadBytes::DEFAULT)?;
    check_assert_eq!(
        (header.command, header.correlation, reply),
        (IpcCommand::Shutdown, 42, Reply::ShuttingDown)
    );

    let status = until(|| Ok(server.child.try_wait()?))?;
    check_condition!(status.success(), "server exit: {status}");
    check_condition!(!server.socket.try_exists()?);
    // The server has exited. Every reply must already be readable, then EOF.
    slow.set_nonblocking(true)?;
    let mut received = Vec::new();
    slow.read_to_end(&mut received)?;
    check_assert_eq!(received, expected);
    Ok(())
}
