#![forbid(unsafe_code)]

use super::{IpcServer, IpcServerError, MAX_CLIENTS, MagicValidationState};
use crate::server::{ClientConnection, ClosePolicy, now};
use arrayvec::ArrayVec;

impl IpcServer {
    /// Connections closed to make room for a newcomer.
    #[must_use]
    pub const fn displaced_clients(&self) -> u64 {
        self.displaced_clients
    }

    #[must_use]
    pub const fn rejected_clients(&self) -> u64 {
        self.rejected_clients
    }

    #[must_use]
    pub fn has_pending_responses(&self) -> bool {
        self.clients
            .values()
            .any(|client| !client.write_buffer.is_empty())
    }

    pub(super) fn has_ready_work(&self) -> bool {
        (!self.shutdown_requested && self.accept_ready)
            || self.clients.values().any(|client| {
                client.write_ready
                    || (!self.shutdown_requested
                        && client.read_ready
                        && client.write_buffer.is_empty())
            })
    }

    pub(super) fn client_tokens(
        &self,
        first: usize,
    ) -> Result<ArrayVec<usize, MAX_CLIENTS>, IpcServerError> {
        let mut tokens = ArrayVec::new();
        for token in self.clients.keys().copied().filter(|token| *token >= first) {
            tokens
                .try_push(token)
                .map_err(|_| IpcServerError::TooManyClients)?;
        }
        Ok(tokens)
    }
}

pub(super) fn accept_stream(
    listener: &std::os::unix::net::UnixListener,
) -> std::io::Result<mio::net::UnixStream> {
    let (stream, _) = listener.accept()?;
    stream.set_nonblocking(true)?;
    Ok(mio::net::UnixStream::from_std(stream))
}

pub(super) fn new_client(stream: mio::net::UnixStream) -> ClientConnection {
    ClientConnection {
        stream,
        read_buffer: Vec::new(),
        write_buffer: Vec::new(),
        magic_state: MagicValidationState::AwaitingMagic,
        read_ready: true,
        write_ready: false,
        close_policy: ClosePolicy::KeepAlive,
        last_activity: now(),
    }
}
