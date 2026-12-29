#![forbid(unsafe_code)]

use super::{AcceptOutcome, AcceptStep, accept_stream};
use super::{IpcServer, IpcServerError, MAX_CLIENTS};
use mio::{Interest, Token, net::UnixStream};
use std::collections::BTreeSet;

type Check = Result<(), Box<dyn std::error::Error>>;

// Each ListenerAccept row starts a separate turn: Stop must not feed the next row.
pub(in crate::server) fn accept_edge(
    outcome: AcceptOutcome,
    last: bool,
    step: AcceptStep,
) -> Check {
    use std::io::ErrorKind;
    let path = crate::tests::temp_socket_path("accept_edge");
    let mut server = IpcServer::bind(&path)?;
    let incoming = match outcome {
        AcceptOutcome::Accepted => {
            let _peer = std::os::unix::net::UnixStream::connect(&path)?;
            Ok(accept_stream(&server.listener)?)
        }
        AcceptOutcome::WouldBlock => accept_stream(&server.listener),
        AcceptOutcome::Interrupted => Err(ErrorKind::Interrupted.into()),
        AcceptOutcome::Failed => Err(ErrorKind::ConnectionReset.into()),
        AcceptOutcome::Broken => Err(ErrorKind::InvalidInput.into()),
    };
    let result = server.accept_step(incoming, last, server.next_token);
    check_assert_eq!(
        server.clients.len(),
        usize::from(outcome == AcceptOutcome::Accepted)
    );
    check_assert_eq!(server.accept_ready, step == AcceptStep::Soon);
    check_assert_eq!(server.accept_deferred, step == AcceptStep::Later);
    if step == AcceptStep::Stop {
        check_condition!(
            matches!(result, Err(IpcServerError::AcceptFailed { source })
            if source.kind() == ErrorKind::InvalidInput)
        );
    } else {
        check_assert_eq!(result?, step == AcceptStep::Continue);
    }
    let deferred = match server.take_client_error() {
        Some(IpcServerError::AcceptFailed { source }) => Some(source.kind()),
        Some(other) => return Err(other.into()),
        None => None,
    };
    check_assert_eq!(
        deferred,
        (step == AcceptStep::Later).then_some(ErrorKind::ConnectionReset)
    );
    Ok(())
}

pub(in crate::server) fn replay() -> Check {
    let rows = include_str!("../../tests/fixtures/client_admission.txt");
    check_assert_eq!(rows.lines().count(), 7);
    for row in rows.lines() {
        replay_edge(row)?;
    }
    Ok(())
}

fn replay_edge(row: &str) -> Check {
    let fields = row.split('|').collect::<Vec<_>>();
    let [room, fault, inserted, displaced, rejected, error, advanced] = fields[..] else {
        return Err(row.into());
    };
    let mut server = IpcServer::bind(&crate::tests::temp_socket_path("admission"))?;
    // Lift the full-table projection to the production limit. Token 1 is
    // the sole old client in Displace, all tokens are fresh in Wait.
    if room != "Free" {
        for _ in 0..MAX_CLIENTS {
            let (stream, _peer) = UnixStream::pair()?;
            server.register_client(stream)?;
        }
    }
    let first_new = if room == "Displace" { 2 } else { 1 };
    let token = if fault == "Overflow" {
        usize::MAX
    } else {
        MAX_CLIENTS + 1
    };
    server.next_token = token;
    let (mut stream, _peer) = UnixStream::pair()?;
    if fault == "Poll" {
        // A duplicate registration fails after register_client consumes a token.
        server
            .poll
            .registry()
            .register(&mut stream, Token(token), Interest::READABLE)?;
    }
    let mut expected = server.clients.keys().copied().collect::<BTreeSet<_>>();
    if displaced == "1" {
        check_condition!(expected.remove(&1));
    }
    if inserted == "1" {
        check_condition!(expected.insert(token));
    }
    server.admit_client(stream, first_new);
    check_assert_eq!(
        server.clients.keys().copied().collect::<BTreeSet<_>>(),
        expected,
        "{row}"
    );
    check_assert_eq!(
        server.next_token.checked_sub(token),
        Some(advanced.parse()?),
        "{row}"
    );
    check_assert_eq!(
        server.displaced_clients(),
        displaced.parse::<u64>()?,
        "{row}"
    );
    check_assert_eq!(server.rejected_clients(), rejected.parse::<u64>()?, "{row}");
    let actual = match server.take_client_error() {
        None => "None",
        Some(IpcServerError::TooManyClients) => "Limit",
        Some(IpcServerError::PollFailed { .. }) => "Poll",
        Some(other) => return Err(other.into()),
    };
    check_assert_eq!(actual, error, "{row}");
    Ok(())
}
