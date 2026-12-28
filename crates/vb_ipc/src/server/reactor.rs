#![forbid(unsafe_code)]
use super::connection_policy::{self, Room};
use super::helpers::MagicValidationState;
use super::impl_::{MAX_CLIENTS, SERVER_TOKEN};
use super::listener_policy::{self, AcceptOutcome, AcceptStep};
use super::{ClientConnection, ClosePolicy, IpcServer, IpcServerError, WorkflowResolver};
use arrayvec::ArrayVec;
use mio::{Interest, Token};
use std::time::{Duration, Instant};
use vb_runtime::runtime::Runtime;

#[cfg(test)]
#[path = "admission_replay.rs"]
pub(super) mod admission_replay;

#[cfg(test)]
#[path = "deadline_dst.rs"]
mod deadline_dst;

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

    pub fn take_client_error(&mut self) -> Option<IpcServerError> {
        self.last_client_error.take()
    }

    pub(super) fn poll_turn(
        &mut self,
        runtime: &mut Runtime,
        timeout: Option<Duration>,
        mut resolver: Option<&mut dyn WorkflowResolver>,
    ) -> Result<(), IpcServerError> {
        let timeout = if self.has_ready_work() {
            Some(Duration::ZERO)
        } else {
            self.effective_poll_timeout(self.retry_timeout(timeout), super::now())
        };
        self.wait_for_events(timeout)?;
        self.record_events();
        let first_new = self.next_token;
        self.service_clients(runtime, super::borrow_workflow_resolver(&mut resolver), 0)?;
        self.accept_pending(first_new)?;
        self.service_clients(runtime, resolver, first_new)?;
        self.evict_idle_clients(super::now());
        Ok(())
    }

    /// A signal, a debugger or suspend and resume interrupts the wait without
    /// any event. That is an empty turn, not a broken server.
    fn wait_for_events(&mut self, timeout: Option<Duration>) -> Result<(), IpcServerError> {
        match self.poll.poll(&mut self.events, timeout) {
            Ok(()) => Ok(()),
            Err(source) if source.kind() == std::io::ErrorKind::Interrupted => {
                self.events.clear();
                Ok(())
            }
            Err(source) => Err(IpcServerError::PollFailed { source }),
        }
    }

    /// No event announces a connection that could not be taken.
    fn retry_timeout(&self, requested: Option<Duration>) -> Option<Duration> {
        const ACCEPT_RETRY: Duration = Duration::from_millis(100);
        if self.accept_deferred {
            Some(requested.map_or(ACCEPT_RETRY, |limit| limit.min(ACCEPT_RETRY)))
        } else {
            requested
        }
    }

    fn effective_poll_timeout(
        &self,
        requested: Option<Duration>,
        now: Instant,
    ) -> Option<Duration> {
        let min_remaining = self
            .clients
            .values()
            .map(|client| {
                let elapsed = now.saturating_duration_since(client.last_activity);
                self.idle_timeout.saturating_sub(elapsed)
            })
            .min();
        match (requested, min_remaining) {
            (Some(req), Some(rem)) => Some(req.min(rem)),
            (Some(req), None) => Some(req),
            (None, Some(rem)) => Some(rem),
            (None, None) => None,
        }
    }

    fn evict_idle_clients(&mut self, now: Instant) {
        let mut expired = ArrayVec::<usize, MAX_CLIENTS>::new();
        for (&token, client) in &self.clients {
            if now.saturating_duration_since(client.last_activity) >= self.idle_timeout
                && expired.try_push(token).is_err()
            {
                break;
            }
        }
        for token in expired {
            self.remove_client(token);
        }
    }

    fn has_ready_work(&self) -> bool {
        (!self.shutdown_requested && self.accept_ready)
            || self.clients.values().any(|client| {
                client.write_ready
                    || (!self.shutdown_requested
                        && client.read_ready
                        && client.write_buffer.is_empty())
            })
    }

    fn record_events(&mut self) {
        for event in &self.events {
            if event.token() == SERVER_TOKEN {
                self.accept_ready = true;
            } else if let Some(client) = self.clients.get_mut(&event.token().0) {
                client.read_ready |= event.is_readable() || event.is_read_closed();
                client.write_ready |= !client.write_buffer.is_empty()
                    && (event.is_writable() || event.is_write_closed());
            }
        }
    }

    /// Connections with a token from `first_new` on came in during this turn.
    fn accept_pending(&mut self, first_new: usize) -> Result<(), IpcServerError> {
        if self.shutdown_requested || !(self.accept_ready || self.accept_deferred) {
            return Ok(());
        }
        for calls_left in (0..MAX_CLIENTS).rev() {
            if self.room(first_new) == Room::Wait {
                self.accept_ready = true;
                break;
            }
            let accepted = accept_stream(&self.listener);
            if !self.accept_step(accepted, calls_left == 0, first_new)? {
                break;
            }
        }
        Ok(())
    }

    fn accept_step(
        &mut self,
        accepted: std::io::Result<mio::net::UnixStream>,
        last: bool,
        first_new: usize,
    ) -> Result<bool, IpcServerError> {
        let step = listener_policy::next(accept_outcome(&accepted), last);
        self.accept_ready = step == AcceptStep::Soon;
        self.accept_deferred = step == AcceptStep::Later;
        match (step, accepted) {
            (_, Ok(stream)) => self.admit_client(stream, first_new),
            (AcceptStep::Stop, Err(source)) => return Err(IpcServerError::AcceptFailed { source }),
            (AcceptStep::Later, Err(source)) => {
                self.last_client_error = Some(IpcServerError::AcceptFailed { source });
            }
            _ => {}
        }
        Ok(step == AcceptStep::Continue)
    }

    fn room(&self, first_new: usize) -> Room {
        let fresh = self
            .clients
            .keys()
            .filter(|token| **token >= first_new)
            .count();
        connection_policy::room(self.clients.len(), fresh, MAX_CLIENTS)
    }

    fn admit_client(&mut self, stream: mio::net::UnixStream, first_new: usize) {
        let placed = match self.room(first_new) {
            Room::Free => true,
            Room::Displace => self.displace_idlest(first_new),
            Room::Wait => false,
        };
        let admitted = if placed {
            self.register_client(stream)
        } else {
            Err(IpcServerError::TooManyClients)
        };
        if let Err(error) = admitted {
            self.rejected_clients = self.rejected_clients.saturating_add(1);
            self.last_client_error = Some(error);
        }
    }

    fn displace_idlest(&mut self, first_new: usize) -> bool {
        let idlest = self
            .clients
            .iter()
            .filter(|(token, _)| **token < first_new)
            .min_by_key(|(token, client)| (client.last_activity, **token))
            .map(|(token, _)| *token);
        let Some(token) = idlest else {
            return false;
        };
        self.remove_client(token);
        self.displaced_clients = self.displaced_clients.saturating_add(1);
        true
    }

    #[cfg(test)]
    pub(crate) fn accept_client(&mut self) -> Result<(), IpcServerError> {
        if self.clients.len() >= MAX_CLIENTS {
            return Err(IpcServerError::TooManyClients);
        }
        let stream = accept_stream(&self.listener)
            .map_err(|source| IpcServerError::AcceptFailed { source })?;
        self.register_client(stream)
    }

    fn register_client(&mut self, mut stream: mio::net::UnixStream) -> Result<(), IpcServerError> {
        let token = Token(self.next_token);
        self.next_token = self
            .next_token
            .checked_add(1)
            .ok_or(IpcServerError::TooManyClients)?;
        self.poll
            .registry()
            .register(&mut stream, token, Interest::READABLE)
            .map_err(|source| IpcServerError::PollFailed { source })?;
        drop(self.clients.insert(token.0, new_client(stream)));
        Ok(())
    }

    fn client_tokens(&self, first: usize) -> Result<ArrayVec<usize, MAX_CLIENTS>, IpcServerError> {
        let mut tokens = ArrayVec::new();
        for token in self.clients.keys().copied().filter(|token| *token >= first) {
            tokens
                .try_push(token)
                .map_err(|_| IpcServerError::TooManyClients)?;
        }
        Ok(tokens)
    }

    fn service_clients(
        &mut self,
        runtime: &mut Runtime,
        resolver: Option<&mut dyn WorkflowResolver>,
        first: usize,
    ) -> Result<(), IpcServerError> {
        let tokens = self.client_tokens(first)?;
        let mut resolver = resolver;
        for token in tokens {
            let resolution = super::borrow_workflow_resolver(&mut resolver);
            let result = self.service_client(token, runtime, resolution);
            self.apply_client_result(token, result)?;
        }
        Ok(())
    }

    fn apply_client_result(
        &mut self,
        token: usize,
        result: Result<bool, IpcServerError>,
    ) -> Result<(), IpcServerError> {
        match result {
            Ok(true) => self.remove_client(token),
            Ok(false) => {}
            Err(
                error @ (IpcServerError::ResponseEncodeFailed
                | IpcServerError::ResponsePending
                | IpcServerError::SubmissionFailed { .. }),
            ) => return Err(error),
            Err(error) => {
                self.last_client_error = Some(error);
                self.remove_client(token);
            }
        }
        Ok(())
    }

    fn service_client(
        &mut self,
        token: usize,
        runtime: &mut Runtime,
        resolver: Option<&mut dyn WorkflowResolver>,
    ) -> Result<bool, IpcServerError> {
        if self.clients.get(&token).is_some_and(|c| c.write_ready) && self.handle_writable(token)? {
            return Ok(true);
        }
        if !self.shutdown_requested
            && self
                .clients
                .get(&token)
                .is_some_and(|c| c.read_ready && c.write_buffer.is_empty())
        {
            return self.handle_readable(token, runtime, resolver);
        }
        Ok(false)
    }

    pub(crate) fn remove_client(&mut self, token: usize) {
        if let Some(mut client) = self.clients.remove(&token)
            && let Err(source) = self.poll.registry().deregister(&mut client.stream)
        {
            self.last_client_error = Some(IpcServerError::PollFailed { source });
        }
    }
}

/// The accept call of mio 1.2 decodes the address of the peer and panics when a
/// path fills all 108 bytes of it. The standard library only stores the address.
fn accept_stream(
    listener: &std::os::unix::net::UnixListener,
) -> std::io::Result<mio::net::UnixStream> {
    let (stream, _) = listener.accept()?;
    stream.set_nonblocking(true)?;
    Ok(mio::net::UnixStream::from_std(stream))
}

fn accept_outcome<T>(accepted: &std::io::Result<T>) -> AcceptOutcome {
    use std::io::ErrorKind::{Interrupted, InvalidInput, WouldBlock};
    const BAD_DESCRIPTOR: i32 = 9;
    match accepted {
        Ok(_) => AcceptOutcome::Accepted,
        Err(source) => match source.kind() {
            WouldBlock => AcceptOutcome::WouldBlock,
            Interrupted => AcceptOutcome::Interrupted,
            InvalidInput => AcceptOutcome::Broken,
            _ if source.raw_os_error() == Some(BAD_DESCRIPTOR) => AcceptOutcome::Broken,
            _ => AcceptOutcome::Failed,
        },
    }
}

fn new_client(stream: mio::net::UnixStream) -> ClientConnection {
    ClientConnection {
        stream,
        read_buffer: Vec::new(),
        write_buffer: Vec::new(),
        magic_state: MagicValidationState::AwaitingMagic,
        read_ready: true,
        write_ready: false,
        close_policy: ClosePolicy::KeepAlive,
        last_activity: super::now(),
    }
}
