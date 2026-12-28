//! Two clients of one IPC server send what the input says, in pieces and interleaved.
//! Whatever they send, the server keeps polling, frames its answers correctly and still
//! answers a client that comes later.
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use vb_ipc::server::IpcServer;
use vb_ipc::{IPC_HEADER_LEN, IpcCommand};
use vb_runtime::journal::VolatileRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

const MAX_STEPS: usize = 48;
const LAST_CORRELATION: u64 = u64::MAX;
type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Panics if the server stops serving. Trouble of the test machine itself, such as no
/// room for a socket, ends the run without a verdict.
pub fn fuzz_ipc_reactor(data: &[u8]) {
    let Ok(directory) = tempfile::tempdir() else {
        return;
    };
    let path = directory.path().join("s");
    let Ok(mut session) = Session::start(&path) else {
        return;
    };
    for step in (Steps { rest: data }).take(MAX_STEPS) {
        session.apply(step);
        if session.clients.iter().any(Client::stopped_the_server) {
            return;
        }
    }
    let answered = session.answers_a_new_client();
    assert!(
        matches!(answered, Ok(true)),
        "no answer for a new client: {answered:?}"
    );
}

struct Step<'a> {
    client: usize,
    kind: u8,
    bytes: &'a [u8],
}

/// Reads one control byte, one length byte and that many bytes for each step.
struct Steps<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Steps<'a> {
    type Item = Step<'a>;

    fn next(&mut self) -> Option<Step<'a>> {
        let (&[control, length], rest) = self.rest.split_first_chunk::<2>()?;
        let (bytes, rest) = rest.split_at(usize::from(length).min(rest.len()));
        self.rest = rest;
        Some(Step {
            client: usize::from(control & 1),
            kind: (control >> 1) & 3,
            bytes,
        })
    }
}

struct Session<'a> {
    path: &'a Path,
    server: IpcServer,
    runtime: Runtime,
    clients: [Client; 2],
}

struct Client {
    stream: UnixStream,
    received: Vec<u8>,
}

impl Client {
    fn connect(path: &Path) -> Outcome<Self> {
        let stream = UnixStream::connect(path)?;
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            received: Vec::new(),
        })
    }

    /// The server may have closed the connection already; that is its right.
    fn send(&mut self, bytes: &[u8]) {
        let _closed_by_server = self.stream.write_all(bytes);
    }

    fn receive(&mut self) {
        let mut chunk = [0u8; 4096];
        for _ in 0..64 {
            match self.stream.read(&mut chunk) {
                Ok(0) => return,
                Ok(count) => self.received.extend(chunk.iter().take(count)),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    }

    /// The correlations of the complete answers so far. Every one must be a valid frame.
    fn answers(&self) -> Vec<u64> {
        let mut rest = self.received.as_slice();
        let mut correlations = Vec::new();
        while let Some((header, tail)) = rest.split_first_chunk::<IPC_HEADER_LEN>() {
            let header = vb_ipc::decode_frame_header(header);
            assert!(header.is_ok(), "the server sent a broken frame: {header:?}");
            let Ok(header) = header else {
                return correlations;
            };
            let length = usize::try_from(header.payload_len).unwrap_or(usize::MAX);
            let Some(after) = tail.get(length..) else {
                return correlations;
            };
            correlations.push(header.correlation);
            rest = after;
        }
        correlations
    }

    /// Whether a client asked the server to stop and was told that it does.
    fn stopped_the_server(&self) -> bool {
        let headers = self
            .received
            .windows(IPC_HEADER_LEN)
            .filter_map(|bytes| bytes.first_chunk());
        let mut headers = headers.filter_map(|header| vb_ipc::decode_frame_header(header).ok());
        headers.any(|header| header.command == IpcCommand::Shutdown)
    }
}

impl<'a> Session<'a> {
    fn start(path: &'a Path) -> Outcome<Self> {
        let runtime = Runtime::new(
            std::num::NonZeroUsize::MIN,
            ShardConfig::default(),
            VolatileRuntimeJournal::shared(),
        )?;
        let server = IpcServer::bind(path)?;
        let clients = [Client::connect(path)?, Client::connect(path)?];
        let mut session = Self {
            path,
            server,
            runtime,
            clients,
        };
        session.poll();
        Ok(session)
    }

    fn poll(&mut self) {
        let polled = self
            .server
            .poll_once(&mut self.runtime, Some(Duration::ZERO));
        assert!(polled.is_ok(), "a client stopped the server: {polled:?}");
        let _outcome_of_the_command = self.runtime.tick_all();
        for client in &mut self.clients {
            client.receive();
            let _checked = client.answers();
        }
    }

    fn apply(&mut self, step: Step<'_>) {
        let bytes = match step.kind {
            0 => step.bytes.to_vec(),
            3 => {
                if let (Ok(client), Some(slot)) = (
                    Client::connect(self.path),
                    self.clients.get_mut(step.client),
                ) {
                    *slot = client;
                }
                step.bytes.to_vec()
            }
            _ => frame(step.bytes),
        };
        let split = if step.kind == 2 {
            bytes.len() / 2
        } else {
            bytes.len()
        };
        let (first, second) = bytes.split_at(split);
        for part in [first, second] {
            if let Some(client) = self.clients.get_mut(step.client) {
                client.send(part);
            }
            self.poll();
        }
    }

    fn answers_a_new_client(&mut self) -> Outcome<bool> {
        let mut client = Client::connect(self.path)?;
        let health = vb_ipc::encode_frame(IpcCommand::Health, 0, LAST_CORRELATION, &[])?;
        client.send(&health);
        for _ in 0..32 {
            self.poll();
            client.receive();
            if client.answers().contains(&LAST_CORRELATION) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// A frame with the command of the first byte and the rest as its payload.
fn frame(bytes: &[u8]) -> Vec<u8> {
    let (command, payload) = bytes
        .split_first()
        .map_or((10, bytes), |(first, rest)| (*first, rest));
    let command = IpcCommand::from_u16(u16::from(command % 20)).unwrap_or(IpcCommand::Health);
    let correlation = u64::try_from(payload.len()).unwrap_or(0);
    vb_ipc::encode_frame(command, 0, correlation, payload).unwrap_or_default()
}
