use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use tokio::sync::oneshot;
use turmoil::net::UdpSocket;
use vb_ipc::server::dispatch::dispatch_external_command;

#[derive(Serialize, Deserialize)]
pub(super) struct Exchange {
    at: u64,
    received: Duration,
    completed: Duration,
    request: Vec<u8>,
    response: Vec<u8>,
    delivered: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Archive {
    pub(super) first: String,
    frames: Vec<Exchange>,
}

pub(super) enum Link<'a> {
    Local,
    Record(&'a mut Archive),
    Replay(std::slice::Iter<'a, Exchange>),
}

impl Archive {
    pub(super) fn new(first: &str) -> Self {
        Self {
            first: first.to_owned(),
            frames: Vec::new(),
        }
    }

    pub(super) fn load(path: std::ffi::OsString) -> TestResult<Self> {
        let mut bytes = Vec::new();
        std::fs::File::open(path)?
            .take(65537)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 65536)?;
        let (archive, rest) = postcard::take_from_bytes(&bytes)?;
        ensure!(rest.is_empty())?;
        Ok(archive)
    }

    pub(super) fn save(&self) -> TestResult {
        let dir = std::env::var_os("VB_DST_ARTIFACT_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&dir)?;
        let mut file = tempfile::Builder::new()
            .prefix("ipc-")
            .suffix(".trace")
            .tempfile_in(dir)?;
        file.write_all(&postcard::to_allocvec(self)?)?;
        eprintln!("cargo dst replay-ipc {}", file.keep()?.1.display());
        Ok(())
    }

    pub(super) fn replay(&self) -> Link<'_> {
        Link::Replay(self.frames.iter())
    }
}

impl Link<'_> {
    pub(super) fn finish(self) -> TestResult {
        if let Self::Replay(mut rest) = self {
            ensure!(rest.next().is_none())?;
        }
        Ok(())
    }

    pub(super) fn request(
        &mut self,
        node: &mut Node,
        resolver: &mut Resolver<'_>,
        command: IpcCommand,
        payload: IpcPayload,
        at: u64,
        lost: bool,
    ) -> TestResult<IpcResponse> {
        let wire = encode_frame(command, 0, CORRELATION, &postcard::to_allocvec(&payload)?)?;
        let mut apply = |bytes: &[u8]| -> TestResult<Vec<u8>> {
            let (raw, body) = bytes
                .split_at_checked(IPC_HEADER_LEN)
                .ok_or("short external frame")?;
            let frame = decode_frame(
                raw.try_into()?,
                Bytes::copy_from_slice(body),
                MaxPayloadBytes::DEFAULT,
            )?;
            let header = frame.header();
            let reply = dispatch_external_command(
                &header,
                frame.payload().bytes(),
                &mut node.runtime,
                Some(resolver),
            )?;
            Ok(encode_frame(
                header.command,
                0,
                header.correlation,
                &postcard::to_allocvec(&reply)?,
            )?)
        };
        let exchange = match self {
            Self::Local => return Err("missing network adapter".into()),
            Self::Record(archive) => {
                let exchange = transport(&wire, at, lost, apply)?;
                archive.frames.push(exchange);
                archive.frames.last().ok_or("missing recorded exchange")?
            }
            Self::Replay(frames) => {
                let e = frames.next().ok_or("missing replayed exchange")?;
                try_assert_eq!(&e.request, &wire)?;
                try_assert_eq!(e.at, at)?;
                try_assert_eq!(&apply(&e.request)?, &e.response)?;
                e
            }
        };
        try_assert_eq!(&exchange.request, &wire)?;
        ensure!(
            exchange.received > Duration::ZERO
                && exchange.received < exchange.completed
                && exchange.completed < Duration::from_secs(1)
        )?;
        try_assert_eq!(
            exchange.delivered.as_ref(),
            (!lost).then_some(&exchange.response)
        )?;
        let (raw, body) = exchange
            .response
            .split_at_checked(IPC_HEADER_LEN)
            .ok_or("short external response")?;
        let header = IpcFrameHeader::decode(raw.try_into()?, MaxPayloadBytes::DEFAULT)?;
        try_assert_eq!(
            header,
            IpcFrameHeader::new(command, 0, CORRELATION, u32::try_from(body.len())?)
        )?;
        let (reply, tail) = postcard::take_from_bytes(body)?;
        ensure!(tail.is_empty())?;
        Ok(reply)
    }
}

fn transport(
    wire: &[u8],
    at: u64,
    lost: bool,
    apply: impl FnOnce(&[u8]) -> TestResult<Vec<u8>>,
) -> TestResult<Exchange> {
    let (send, mut inbound) = oneshot::channel();
    let (respond, response) = oneshot::channel::<Vec<u8>>();
    let (complete, mut receipt) = oneshot::channel();
    let mut sim = turmoil::Builder::new()
        .epoch(std::time::UNIX_EPOCH)
        .rng_seed(at)
        .min_message_latency(Duration::from_millis(1))
        .max_message_latency(Duration::from_millis(3))
        .simulation_duration(Duration::from_millis(100))
        .build();
    sim.client("owner", async move {
        let socket = UdpSocket::bind("0.0.0.0:9400").await?;
        let mut buf = [0; 1024];
        let (len, peer) = socket.recv_from(&mut buf).await?;
        send.send(buf.get(..len).ok_or("invalid request")?.to_vec())
            .map_err(|_| "missing owner")?;
        socket.send_to(&response.await?, peer).await?;
        Ok(())
    });
    let bytes = wire.to_owned();
    sim.client("caller", async move {
        let socket = UdpSocket::bind("0.0.0.0:9500").await?;
        tokio::time::sleep(Duration::from_millis(4)).await;
        if lost {
            turmoil::partition_oneway("owner", "caller");
        }
        socket.send_to(&bytes, ("owner", 9400)).await?;
        let mut buf = [0; 1024];
        let delivered =
            match tokio::time::timeout(Duration::from_millis(30), socket.recv_from(&mut buf)).await
            {
                Ok(result) => Some(buf.get(..result?.0).ok_or("invalid response")?.to_vec()),
                Err(_) => None,
            };
        complete.send(delivered).map_err(|_| "missing caller")?;
        Ok(())
    });
    let request = loop {
        if sim.step()? {
            return Err("transport stopped before dispatch".into());
        }
        match inbound.try_recv() {
            Ok(bytes) => break bytes,
            Err(oneshot::error::TryRecvError::Empty) => {}
            Err(error) => return Err(error.into()),
        }
    };
    let received = sim.elapsed();
    let response = apply(&request)?;
    respond
        .send(response.clone())
        .map_err(|_| "missing response sender")?;
    sim.run()?;
    Ok(Exchange {
        at,
        received,
        completed: sim.elapsed(),
        request,
        response,
        delivered: receipt.try_recv()?,
    })
}
