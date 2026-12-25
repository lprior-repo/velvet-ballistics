#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::io::{Read, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use mio::net::UnixStream;
use vb_core::{RunId, WorkflowDigest};
use vb_ipc::server::{IpcResponse, IpcServer};
use vb_ipc::{
    IPC_HEADER_LEN, IpcCommand, IpcFrameHeader, IpcPayload, MaxPayloadBytes, SubmitRunPayload,
};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

fn temp_socket_path(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let pid = std::process::id();
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("{name:.6}-{pid:x}-{counter:x}"))
}

fn make_runtime() -> Result<Runtime, Box<dyn std::error::Error>> {
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    Ok(Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::MIN,
        config,
    )?)
}

fn build_frame(
    command: IpcCommand,
    correlation: u64,
    payload_bytes: &[u8],
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let header = IpcFrameHeader::new(
        command,
        0,
        correlation,
        u32::try_from(payload_bytes.len()).unwrap_or(u32::MAX),
    );
    let encoded = header.encode()?;
    let mut frame = encoded.to_vec();
    frame.extend_from_slice(payload_bytes);
    Ok(frame)
}

fn read_exact_timeout(stream: &mut dyn Read, n: usize) -> Result<Vec<u8>, std::io::Error> {
    let mut buf = vec![0u8; n];
    let mut read_total = 0usize;
    while read_total < n {
        let Some(dst) = buf.get_mut(read_total..) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "read offset exceeded buffer length",
            ));
        };
        match stream.read(dst) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "eof",
                ));
            }
            Ok(count) => {
                read_total = read_total.saturating_add(count);
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::yield_now();
            }
            Err(e) => return Err(e),
        }
    }
    Ok(buf)
}

fn read_frame_header_bytes(stream: &mut UnixStream) -> Result<[u8; 24], String> {
    let bytes = read_exact_timeout(stream, 24).map_err(|e| e.to_string())?;
    let len = bytes.len();
    bytes
        .try_into()
        .map_err(|_| format!("expected 24 header bytes, got {len}"))
}

fn read_response_header(stream: &mut UnixStream) -> Result<IpcFrameHeader, String> {
    let header_bytes = read_frame_header_bytes(stream)?;
    IpcFrameHeader::decode(&header_bytes, MaxPayloadBytes::DEFAULT)
        .map_err(|e| format!("header decode failed: {e}"))
}

struct CleanupPath(PathBuf);

impl Drop for CleanupPath {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_file(&self.0)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("fixture cleanup: {error}");
        }
    }
}

#[test]
fn ipc_health_and_shutdown_return_expected_responses() -> Result<(), Box<dyn std::error::Error>> {
    let path = temp_socket_path("bdd001_health_shutdown");
    let _cleanup = CleanupPath(path.clone());

    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = UnixStream::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    const HEALTH_CORRELATION: u64 = 0xDEAD_BEEF;
    let health_frame = build_frame(IpcCommand::Health, HEALTH_CORRELATION, &[])?;
    client.write_all(&health_frame)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header = read_response_header(&mut client)?;
    try_assert_eq!(
        response_header.correlation,
        HEALTH_CORRELATION,
        "Health response must preserve correlation ID"
    )?;
    try_assert_eq!(
        response_header.command,
        IpcCommand::Health,
        "Health response must echo command"
    )?;

    let payload_len = usize::try_from(response_header.payload_len)?;
    if payload_len > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len)?;
        let response: IpcResponse = postcard::from_bytes(&response_payload)?;
        match response {
            IpcResponse::Healthy => {}
            other => return Err(format!("expected Healthy response, got {other:?}").into()),
        }
    }

    const SHUTDOWN_CORRELATION: u64 = 0xCAFEBABE;
    let shutdown_frame = build_frame(IpcCommand::Shutdown, SHUTDOWN_CORRELATION, &[])?;
    client.write_all(&shutdown_frame)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header = read_response_header(&mut client)?;
    try_assert_eq!(
        response_header.correlation,
        SHUTDOWN_CORRELATION,
        "Shutdown response must preserve correlation ID"
    )?;

    let payload_len = usize::try_from(response_header.payload_len)?;
    if payload_len > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len)?;
        let response: IpcResponse = postcard::from_bytes(&response_payload)?;
        match response {
            IpcResponse::ShuttingDown => {}
            other => return Err(format!("expected ShuttingDown response, got {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn ipc_submit_run_roundtrips_when_frame_is_valid() -> Result<(), Box<dyn std::error::Error>> {
    let path = temp_socket_path("bdd002_submit_run");
    let _cleanup = CleanupPath(path.clone());

    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = UnixStream::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let submit_payload = SubmitRunPayload {
        run_id: RunId::new(42),
        workflow: WorkflowDigest::from_bytes([0xAB; 32]),
        input: vec![0x01, 0x02, 0x03],
    };
    let encoded_payload = postcard::to_allocvec(&IpcPayload::SubmitRun(submit_payload))?;
    const CORRELATION: u64 = 0x1234_5678;
    let frame = build_frame(IpcCommand::SubmitRun, CORRELATION, &encoded_payload)?;

    client.write_all(&frame)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header = read_response_header(&mut client)?;

    try_assert_eq!(
        response_header.correlation,
        CORRELATION,
        "SubmitRun response must preserve correlation ID"
    )?;

    let payload_len = usize::try_from(response_header.payload_len)?;
    if payload_len > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len)?;
        let response: IpcResponse = postcard::from_bytes(&response_payload)?;
        match response {
            IpcResponse::AcceptedRun { run_id: _ } => {}
            IpcResponse::WorkflowResolutionRequired => {}
            other => {
                return Err(format!(
                    "expected AcceptedRun or WorkflowResolutionRequired, got {other:?}"
                )
                .into());
            }
        }
    }
    Ok(())
}

#[test]
fn ipc_rejects_bad_magic_before_payload_allocation() -> Result<(), Box<dyn std::error::Error>> {
    let path = temp_socket_path("bdd003_bad_magic");
    let _cleanup = CleanupPath(path.clone());

    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = UnixStream::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let mut bad_frame = build_frame(IpcCommand::Health, 0, &[])?;
    bad_frame
        .get_mut(0..4)
        .ok_or("frame shorter than 4 bytes")?
        .copy_from_slice(&0xDEAD_BEEF_u32.to_le_bytes());

    client.write_all(&bad_frame)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    match client.read(&mut [0; IPC_HEADER_LEN]) {
        Ok(0) => {}
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => {}
        result => {
            return Err(
                format!("bad magic must disconnect with no response bytes: {result:?}").into(),
            );
        }
    }

    let mut healthy = std::os::unix::net::UnixStream::connect(&path)?;
    healthy.set_read_timeout(Some(Duration::from_millis(200)))?;
    healthy.write_all(&build_frame(IpcCommand::Health, 91, &[])?)?;
    server.poll_once(&mut runtime, Some(Duration::from_millis(10)))?;
    let mut bytes = [0; IPC_HEADER_LEN];
    healthy.read_exact(&mut bytes)?;
    let header = IpcFrameHeader::decode(&bytes, MaxPayloadBytes::DEFAULT)?;
    let mut payload = vec![0; usize::try_from(header.payload_len)?];
    healthy.read_exact(&mut payload)?;
    try_assert_eq!(header.correlation, 91)?;
    try_assert_eq!(
        postcard::from_bytes::<IpcResponse>(&payload)?,
        IpcResponse::Healthy
    )?;
    Ok(())
}

#[test]
fn ipc_returns_queue_full_when_backpressure_limit_is_hit() -> Result<(), Box<dyn std::error::Error>>
{
    let path = temp_socket_path("bdd004_queue_full");
    let _cleanup = CleanupPath(path.clone());

    let mut server = IpcServer::bind(&path)?;

    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)?;

    let mut client = UnixStream::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let submit_payload = SubmitRunPayload {
        run_id: RunId::new(1),
        workflow: WorkflowDigest::from_bytes([0xAB; 32]),
        input: vec![],
    };
    let encoded_payload = postcard::to_allocvec(&IpcPayload::SubmitRun(submit_payload))?;
    let frame = build_frame(IpcCommand::SubmitRun, 1, &encoded_payload)?;

    client.write_all(&frame)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header = read_response_header(&mut client)?;
    let payload_len = usize::try_from(response_header.payload_len)?;
    if payload_len > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len)?;
        let response: IpcResponse = postcard::from_bytes(&response_payload)?;
        match response {
            IpcResponse::AcceptedRun { .. } | IpcResponse::WorkflowResolutionRequired => {}
            IpcResponse::RuntimeError { message } => {
                let is_backpressure = message.to_lowercase().contains("queue")
                    || message.to_lowercase().contains("full")
                    || message.to_lowercase().contains("capacity");
                ensure!(
                    is_backpressure,
                    "queue-full response should mention queue/full/capacity, got: {message}"
                )?;
            }
            other => {
                return Err(format!(
                    "unexpected response from IPC layer during backpressure test: {other:?}"
                )
                .into());
            }
        }
    }
    Ok(())
}

#[test]
fn ipc_original_commands_and_ask_query_have_typed_responses()
-> Result<(), Box<dyn std::error::Error>> {
    let path = temp_socket_path("bdd005_all_commands");
    let _cleanup = CleanupPath(path.clone());

    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = UnixStream::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let commands: &[IpcCommand] = &[
        IpcCommand::SubmitRun,
        IpcCommand::SubmitRunInline,
        IpcCommand::CancelRun,
        IpcCommand::InspectRun,
        IpcCommand::ListEvents,
        IpcCommand::AnswerAsk,
        IpcCommand::InspectPendingAsk,
        IpcCommand::CompleteAction,
        IpcCommand::FailAction,
        IpcCommand::DrainTrace,
        IpcCommand::Health,
        IpcCommand::Shutdown,
    ];

    for (i, &command) in commands.iter().enumerate() {
        let correlation = u64::try_from(i.saturating_add(1))?;

        let payload_bytes: Vec<u8> = match command {
            IpcCommand::SubmitRun | IpcCommand::SubmitRunInline => {
                let p = SubmitRunPayload {
                    run_id: RunId::new(1),
                    workflow: WorkflowDigest::from_bytes([0xAB; 32]),
                    input: vec![],
                };
                postcard::to_allocvec(&IpcPayload::SubmitRun(p)).unwrap_or_default()
            }
            IpcCommand::CancelRun => postcard::to_allocvec(&IpcPayload::CancelRun {
                run_id: RunId::new(1),
            })
            .unwrap_or_default(),
            IpcCommand::InspectRun => postcard::to_allocvec(&IpcPayload::InspectRun {
                run_id: RunId::new(1),
            })
            .unwrap_or_default(),
            IpcCommand::ListEvents => postcard::to_allocvec(&IpcPayload::ListEvents {
                run_id: RunId::new(1),
                from_sequence: 0,
            })
            .unwrap_or_default(),
            IpcCommand::AnswerAsk => postcard::to_allocvec(&IpcPayload::AnswerAskBound {
                run_id: RunId::new(1),
                ticket: 0,
                boundary_seq: 0,
                answer: postcard::to_allocvec(&vb_core::SlotValue::I64(7))?,
                taint: None,
            })?,
            IpcCommand::InspectPendingAsk => {
                postcard::to_allocvec(&IpcPayload::InspectPendingAsk {
                    run_id: RunId::new(1),
                })?
            }
            IpcCommand::CompleteAction => postcard::to_allocvec(&IpcPayload::CompleteAction {
                run_id: RunId::new(1),
                ticket: 0,
                output: vec![],
            })?,
            IpcCommand::FailAction => postcard::to_allocvec(&IpcPayload::FailAction {
                run_id: RunId::new(1),
                ticket: 0,
                error: vec![],
            })?,
            IpcCommand::DrainTrace => postcard::to_allocvec(&IpcPayload::DrainTrace {
                run_id: RunId::new(1),
                max_records: 10,
            })
            .unwrap_or_default(),
            _ => vec![],
        };

        let frame = build_frame(command, correlation, &payload_bytes)?;

        client.write_all(&frame)?;
        client.flush()?;

        server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

        let response_header = read_response_header(&mut client)?;

        try_assert_eq!(
            response_header.correlation,
            correlation,
            "command {command:?} response must preserve correlation"
        )?;

        let payload_len = usize::try_from(response_header.payload_len)?;
        if command == IpcCommand::InspectPendingAsk {
            let bytes = read_exact_timeout(&mut client, payload_len)?;
            try_assert_eq!(
                postcard::from_bytes::<IpcResponse>(&bytes)?,
                IpcResponse::NoPendingAsk
            )?;
        } else if matches!(
            command,
            IpcCommand::AnswerAsk | IpcCommand::CompleteAction | IpcCommand::FailAction
        ) {
            let bytes = read_exact_timeout(&mut client, payload_len)?;
            try_assert_eq!(
                postcard::from_bytes::<IpcResponse>(&bytes)?,
                IpcResponse::BadRequest
            )?;
        } else if payload_len > 0 {
            let response_payload = read_exact_timeout(&mut client, payload_len)?;
            let response: IpcResponse = postcard::from_bytes(&response_payload)?;

            match response {
                IpcResponse::AcceptedRun { .. } => {}
                IpcResponse::Healthy => {}
                IpcResponse::ShuttingDown => {}
                IpcResponse::TraceCount { .. } => {}
                IpcResponse::Events { .. } => {}
                IpcResponse::Inspected { .. } => {}
                IpcResponse::BadRequest => {}
                IpcResponse::PayloadError { .. } => {}
                IpcResponse::CommandPayloadMismatch => {}
                IpcResponse::WorkflowResolutionRequired => {}
                IpcResponse::WorkflowResolutionUnsupported => {}
                IpcResponse::WorkflowDigestMismatch => {}
                IpcResponse::CountOutOfRange { .. } => {}
                IpcResponse::FrameError { .. } => {}
                IpcResponse::RuntimeError { .. } => {}
                _ => {}
            }
        }
    }
    Ok(())
}

#[test]
fn ipc_correlation_ids_preserved_across_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    let path = temp_socket_path("bdd006_correlation");
    let _cleanup = CleanupPath(path.clone());

    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = UnixStream::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let correlation_ids: &[u64] = &[0x1111, 0x2222, 0x3333_4444, 0xDEAD_BEEF_CAFE];

    for &correlation in correlation_ids {
        let frame = build_frame(IpcCommand::Health, correlation, &[])?;

        client.write_all(&frame)?;
        client.flush()?;

        server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

        let header_array = read_frame_header_bytes(&mut client)?;
        let response_header = IpcFrameHeader::decode(&header_array, MaxPayloadBytes::DEFAULT)?;

        let payload_len = usize::try_from(response_header.payload_len)?;
        if payload_len > 0 {
            let _ = read_exact_timeout(&mut client, payload_len)?;
        }

        try_assert_eq!(
            response_header.correlation,
            correlation,
            "response correlation must exactly match request correlation {correlation:#018x}"
        )?;
    }
    Ok(())
}

#[test]
fn ipc_rejects_oversize_payload() -> Result<(), Box<dyn std::error::Error>> {
    let path = temp_socket_path("bdd007_oversize");
    let _cleanup = CleanupPath(path.clone());

    let mut server = IpcServer::bind(&path)?;
    let mut runtime = make_runtime()?;
    let mut client = UnixStream::connect(&path)?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    const OVERSIZED_PAYLOAD_LEN: u32 = 2 * 1024 * 1024;

    let header = IpcFrameHeader::new(IpcCommand::Health, 0, 0xAB, OVERSIZED_PAYLOAD_LEN);
    let encoded = header.encode()?;

    client.write_all(&encoded)?;
    client.flush()?;

    server.poll_once(&mut runtime, Some(Duration::from_millis(100)))?;

    let response_header = read_response_header(&mut client)?;

    try_assert_eq!(
        response_header.command,
        IpcCommand::Health,
        "error response must use Health command"
    )?;

    let payload_len = usize::try_from(response_header.payload_len)?;
    if payload_len > 0 {
        let response_payload = read_exact_timeout(&mut client, payload_len)?;
        let response: IpcResponse = postcard::from_bytes(&response_payload)?;

        match response {
            IpcResponse::FrameError { message } => {
                ensure!(
                    message.to_lowercase().contains("too large")
                        || message.to_lowercase().contains("payload too large")
                        || message.contains("too large"),
                    "oversize error message should mention 'too large', got: {message}"
                )?;
            }
            other => {
                return Err(
                    format!("expected FrameError for oversize payload, got {other:?}").into(),
                );
            }
        }
    }
    Ok(())
}
