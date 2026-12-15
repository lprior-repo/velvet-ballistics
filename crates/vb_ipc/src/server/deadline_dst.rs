//! Script reactor turns over real local sockets. Only the script advances idle time.
#![forbid(unsafe_code)]

use super::{IpcServer, MagicValidationState};
use crate::server::{IpcResponse, TEST_NOW, now};
use crate::{IpcCommand, IpcFrameHeader, read_frame_header, read_frame_payload};
use proptest::test_runner::TestCaseError;
use proptest::{prop_assert, prop_assert_eq};
use std::cell::Cell;
use std::io::{ErrorKind, Read, Write};
use std::num::NonZeroUsize;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use vb_runtime::{runtime::Runtime, shard::ShardConfig};

type Check<T = ()> = Result<T, TestCaseError>;

struct Clock<'a> {
    slot: &'a Cell<Option<Instant>>,
    previous: Option<Instant>,
    origin: Instant,
}

impl<'a> Clock<'a> {
    fn start(slot: &'a Cell<Option<Instant>>) -> Self {
        let origin = now();
        Self {
            slot,
            previous: slot.replace(Some(origin)),
            origin,
        }
    }

    fn advance_to(&self, millis: u64) -> Check {
        let at = self
            .origin
            .checked_add(Duration::from_millis(millis))
            .ok_or_else(|| TestCaseError::fail("virtual clock overflow"))?;
        prop_assert!(at >= now());
        self.slot.set(Some(at));
        Ok(())
    }
}

impl Drop for Clock<'_> {
    fn drop(&mut self) {
        self.slot.set(self.previous);
    }
}

struct Reactor {
    server: IpcServer,
    runtime: Runtime,
}

impl Reactor {
    fn new() -> Check<Self> {
        let path = crate::tests::temp_socket_path("deadline");
        let server = IpcServer::bind(&path)?.with_idle_timeout(Duration::from_millis(10));
        let config = ShardConfig {
            policy: vb_core::policy::RuntimePolicy::Relaxed,
            ..ShardConfig::default()
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)?;
        Ok(Self { server, runtime })
    }

    fn connect(&mut self, token: usize) -> Check<UnixStream> {
        let peer = UnixStream::connect(&self.server.socket_path)?;
        peer.set_nonblocking(true)?;
        self.server.accept_client()?;
        let client = self
            .server
            .clients
            .get(&token)
            .ok_or_else(|| TestCaseError::fail("expected fresh client token"))?;
        prop_assert_eq!(client.last_activity, now());
        prop_assert_eq!(client.magic_state, MagicValidationState::AwaitingMagic);
        prop_assert!(client.read_buffer.is_empty() && client.write_buffer.is_empty());
        Ok(peer)
    }

    fn turn(&mut self, readable: Option<usize>) -> Check {
        // Inject readiness before polling, including a deliberate spurious wakeup.
        if let Some(token) = readable {
            let client = self
                .server
                .clients
                .get_mut(&token)
                .ok_or_else(|| TestCaseError::fail("missing scripted client"))?;
            client.read_ready = true;
        }
        self.poll_now()?;
        // A short initial response write can leave a suffix. Give the reactor
        // bounded writable turns without advancing the idle clock.
        for _ in 0..4 {
            if !self.server.has_pending_responses() {
                break;
            }
            self.poll_now()?;
        }
        prop_assert!(!self.server.has_pending_responses());
        Ok(())
    }

    fn poll_now(&mut self) -> Check {
        prop_assert!(
            self.server
                .poll_once(&mut self.runtime, Some(Duration::ZERO))?
        );
        prop_assert_eq!(self.server.take_client_error(), None);
        Ok(())
    }

    fn remaining(&self, millis: u64) -> Check {
        let delay = Duration::from_millis(millis);
        prop_assert_eq!(self.server.effective_poll_timeout(None, now()), Some(delay));
        let cap = Duration::from_millis(2);
        prop_assert_eq!(
            self.server.effective_poll_timeout(Some(cap), now()),
            Some(delay.min(cap))
        );
        Ok(())
    }

    fn partial(&self, bytes: &[u8], state: MagicValidationState, last: Instant) -> Check {
        let client = self
            .server
            .clients
            .get(&1)
            .ok_or_else(|| TestCaseError::fail("partial request was evicted"))?;
        prop_assert_eq!(client.read_buffer.as_slice(), bytes);
        prop_assert_eq!(client.magic_state, state);
        prop_assert_eq!(client.last_activity, last);
        prop_assert!(!client.read_ready);
        Ok(())
    }
}

fn no_reply(peer: &mut UnixStream) -> Check {
    let result = peer.read(&mut [0; 1]);
    prop_assert!(matches!(result, Err(error) if error.kind() == ErrorKind::WouldBlock));
    Ok(())
}

fn healthy_once(peer: &mut UnixStream, correlation: u64) -> Check {
    let header = read_frame_header(peer)?;
    let payload = read_frame_payload(peer, &header)?;
    prop_assert_eq!(
        (header.command, header.correlation),
        (IpcCommand::Health, correlation)
    );
    prop_assert_eq!(
        postcard::from_bytes::<IpcResponse>(&payload)?,
        IpcResponse::Healthy
    );
    no_reply(peer)
}

fn fragmented_prefix(clock: &Clock<'_>, reactor: &mut Reactor, magic: &[u8]) -> Check<UnixStream> {
    let mut active = reactor.connect(1)?;
    let mut idle = reactor.connect(2)?;
    let (prefix, rest) = magic
        .split_at_checked(2)
        .ok_or_else(|| TestCaseError::fail("missing magic prefix"))?;
    active.write_all(prefix)?;
    reactor.turn(Some(1))?;
    reactor.partial(prefix, MagicValidationState::AwaitingMagic, now())?;
    reactor.remaining(10)?;

    clock.advance_to(9)?;
    let progress = now();
    active.write_all(rest)?;
    reactor.turn(Some(1))?;
    reactor.partial(magic, MagicValidationState::MagicValidated, progress)?;
    reactor.remaining(1)?;

    clock.advance_to(10)?;
    reactor.remaining(0)?;
    reactor.turn(None)?;
    prop_assert_eq!(
        reactor.server.client_count(),
        1,
        "idle peer must expire at equality"
    );
    prop_assert_eq!(idle.read(&mut [0; 1])?, 0);
    reactor.remaining(9)?;

    clock.advance_to(18)?;
    reactor.turn(Some(1))?;
    reactor.partial(magic, MagicValidationState::MagicValidated, progress)?;
    reactor.remaining(1)?;
    no_reply(&mut active)?;
    Ok(active)
}

#[derive(Clone, Copy)]
enum Order {
    ReadableFirst,
    TimeoutFirst,
}

fn schedule(clock: &Clock<'_>, order: Order) -> Check {
    let mut reactor = Reactor::new()?;
    let frame = IpcFrameHeader::new(IpcCommand::Health, 0, 71, 0).encode()?;
    let (magic, suffix) = frame
        .split_at_checked(4)
        .ok_or_else(|| TestCaseError::fail("missing frame magic"))?;
    let mut active = fragmented_prefix(clock, &mut reactor, magic)?;
    clock.advance_to(19)?;
    reactor.remaining(0)?;
    match order {
        Order::ReadableFirst => {
            // A ready request is serviced before eviction in the same poll turn.
            active.write_all(suffix)?;
            reactor.turn(Some(1))?;
            healthy_once(&mut active, 71)?;
        }
        Order::TimeoutFirst => {
            // The idle poll completes first. A stale read cannot reach a new peer.
            reactor.turn(None)?;
            prop_assert_eq!(reactor.server.client_count(), 0);
            prop_assert_eq!(active.read(&mut [0; 1])?, 0);
            prop_assert_eq!(reactor.server.effective_poll_timeout(None, now()), None);
            active = reactor.connect(3)?;
            active.write_all(&IpcFrameHeader::new(IpcCommand::Health, 0, 72, 0).encode()?)?;
            prop_assert!(
                reactor
                    .server
                    .handle_readable(1, &mut reactor.runtime, None)?
            );
            no_reply(&mut active)?;
            reactor.turn(Some(3))?;
            healthy_once(&mut active, 72)?;
        }
    }
    reactor.remaining(10)?;
    clock.advance_to(29)?;
    reactor.turn(None)?;
    prop_assert_eq!(reactor.server.client_count(), 0);
    prop_assert_eq!(active.read(&mut [0; 1])?, 0);
    Ok(())
}

#[test]
fn fragmented_clients_obey_exact_idle_deadlines() -> Check {
    TEST_NOW.with(|slot| {
        let previous = slot.get();
        for order in [Order::ReadableFirst, Order::TimeoutFirst] {
            schedule(&Clock::start(slot), order)?;
            prop_assert_eq!(slot.get(), previous);
        }
        Ok(())
    })
}
