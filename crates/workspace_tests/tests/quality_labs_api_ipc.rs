#![forbid(unsafe_code)]
//! Differential API/IPC suite (quality labs `api-ipc`).
//!
//! Oracle A is the direct runtime API: `Runtime::submit_direct`, `tick_all`
//! and `list_events`, with each `TraceEvent` mapped to its public IPC wire
//! form by `trace_event_kind` and sequenced by index.
//! Oracle B is the IPC surface for the same workflow and run identifier:
//! postcard-encoded `IpcPayload` values dispatched either in-process through
//! `dispatch_command_with_resolver` or over a real Unix socket through
//! `IpcServer` and `serve_ipc_with_resolver`.

use std::io::Read;
use std::num::NonZeroUsize;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Duration;

use vb_core::{CompiledWorkflow, RunId, RuntimePolicy, SlotValue, WorkflowDigest};
use vb_ipc::server::dispatch::{dispatch_command_with_resolver, serve_ipc_with_resolver};
use vb_ipc::server::trace::trace_event_kind;
use vb_ipc::server::{IpcResponse, IpcServer, WorkflowResolutionError, WorkflowResolver};
use vb_ipc::{IpcCommand, IpcFrameHeader, IpcPayload, IpcTraceEvent, SubmitRunPayload};
use vb_runtime::journal::{SharedRuntimeJournal, VolatileRuntimeJournal};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_runtime::trace::TraceEvent;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const SOURCE: &[u8] = b"version: velvet-ballistics/v1\nname: api_ipc_differential\nwhen: {manual: {}}\nsteps:\n  - id: seed\n    set: {output: alias, value: '42'}\n  - id: done\n    finish: {result: '$seed'}\n";

fn debug_err<T, E: std::fmt::Debug>(result: Result<T, E>) -> TestResult<T> {
    result.map_err(|error| format!("{error:?}").into())
}

fn run() -> RunId {
    RunId::new(8_101)
}

fn unknown_run() -> RunId {
    RunId::new(8_999)
}

fn workflow() -> TestResult<CompiledWorkflow> {
    vb_compile::compile_workflow(SOURCE).map_err(|error| format!("{error:?}").into())
}

fn runtime() -> TestResult<Runtime> {
    let shared: SharedRuntimeJournal = Arc::new(VolatileRuntimeJournal::new());
    let config = ShardConfig {
        policy: RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    };
    debug_err(Runtime::new(NonZeroUsize::MIN, config, shared))
}

struct Resolver {
    workflow: CompiledWorkflow,
}

impl WorkflowResolver for Resolver {
    fn resolve_workflow(
        &mut self,
        digest: WorkflowDigest,
    ) -> Result<CompiledWorkflow, WorkflowResolutionError> {
        if digest == self.workflow.digest() {
            Ok(self.workflow.clone())
        } else {
            Err(WorkflowResolutionError::NotFound)
        }
    }
}

/// Direct-API oracle: the run's trace as the caller observes it through IPC wire types.
fn direct_typed_trace(runtime: &Runtime, from: u64) -> TestResult<Vec<IpcTraceEvent>> {
    let events: Vec<TraceEvent> = debug_err(runtime.list_events(run()))?;
    let mut typed = Vec::new();
    for (index, event) in events.iter().enumerate() {
        let sequence = u64::try_from(index)?;
        if sequence >= from {
            typed.push(IpcTraceEvent {
                sequence,
                kind: trace_event_kind(event),
            });
        }
    }
    Ok(typed)
}

fn submit_payload(workflow: &CompiledWorkflow) -> TestResult<IpcPayload> {
    let input: Box<[SlotValue]> = Box::from([]);
    Ok(IpcPayload::SubmitRun(SubmitRunPayload {
        run_id: run(),
        workflow: workflow.digest(),
        input: postcard::to_allocvec(&input)?,
    }))
}

fn in_process(
    runtime: &mut Runtime,
    resolver: &mut Resolver,
    command: IpcCommand,
    payload: &IpcPayload,
) -> TestResult<IpcResponse> {
    let bytes = postcard::to_allocvec(payload)?;
    let size = u32::try_from(bytes.len())?;
    let header = IpcFrameHeader::new(command, 0, 11, size);
    Ok(dispatch_command_with_resolver(
        &header,
        &bytes,
        runtime,
        Some(&mut *resolver),
    ))
}

fn socket_dir() -> TestResult<tempfile::TempDir> {
    let dir = tempfile::Builder::new().prefix("s").tempdir()?;
    if dir
        .path()
        .join("api.sock")
        .as_os_str()
        .as_encoded_bytes()
        .len()
        >= 108
    {
        return Err("configured scratch path exceeds Unix socket limit".into());
    }
    Ok(dir)
}

fn over_socket(
    runtime: &mut Runtime,
    resolver: &mut Resolver,
    command: IpcCommand,
    payload: &IpcPayload,
) -> TestResult<IpcResponse> {
    let dir = socket_dir()?;
    let path = dir.path().join("api.sock");
    let mut server = IpcServer::bind(&path)?;
    let mut client = UnixStream::connect(&path)?;
    client.set_read_timeout(Some(Duration::from_millis(250)))?;
    client.set_write_timeout(Some(Duration::from_millis(250)))?;
    let bytes = postcard::to_allocvec(payload)?;
    vb_ipc::frame::write_frame(&mut client, command, 0, 91, &bytes)?;
    client.set_nonblocking(true)?;
    let mut received: Vec<u8> = Vec::new();
    let max_frame = vb_ipc::IPC_HEADER_LEN
        .checked_add(1 << 20)
        .ok_or("response bound overflow")?;
    for _ in 0..256 {
        assert!(serve_ipc_with_resolver(
            &mut server,
            runtime,
            Some(Duration::from_millis(1)),
            Some(&mut *resolver),
        )?);
        if let Some(error) = server.take_client_error() {
            return Err(error.into());
        }
        let mut chunk = [0u8; 4096];
        match client.read(&mut chunk) {
            Ok(0) => return Err("IPC response closed before complete frame".into()),
            Ok(count) => {
                let length = received
                    .len()
                    .checked_add(count)
                    .ok_or("response length overflow")?;
                if length > max_frame {
                    return Err("response exceeded fixture bound".into());
                }
                received.extend_from_slice(chunk.get(..count).ok_or("invalid read length")?);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error.into()),
        }
        if let Some(bytes) = received.get(..vb_ipc::IPC_HEADER_LEN) {
            let header_bytes: [u8; vb_ipc::IPC_HEADER_LEN] = bytes.try_into()?;
            let response_header = vb_ipc::frame::decode_frame_header(&header_bytes)?;
            assert_eq!(response_header.command, command);
            assert_eq!(response_header.correlation, 91);
            let length = vb_ipc::IPC_HEADER_LEN
                .checked_add(usize::try_from(response_header.payload_len)?)
                .ok_or("response frame overflow")?;
            if length > max_frame {
                return Err("response exceeded fixture bound".into());
            }
            if received.len() >= length {
                assert_eq!(received.len(), length);
                let body = received
                    .get(vb_ipc::IPC_HEADER_LEN..length)
                    .ok_or("missing response body")?;
                let (response, remainder) = postcard::take_from_bytes::<IpcResponse>(body)?;
                assert!(remainder.is_empty());
                return Ok(response);
            }
        }
    }
    Err("IPC exchange exceeded 256 bounded service turns".into())
}

#[test]
fn direct_api_and_socket_ipc_produce_identical_typed_traces() -> TestResult {
    let workflow = workflow()?;

    let mut direct = runtime()?;
    debug_err(direct.submit_direct(run(), workflow.clone()))?;
    debug_err(direct.tick_all())?;
    let expected = direct_typed_trace(&direct, 0)?;
    assert!(!expected.is_empty());

    let mut ipc = runtime()?;
    let mut resolver = Resolver {
        workflow: workflow.clone(),
    };
    let accepted = over_socket(
        &mut ipc,
        &mut resolver,
        IpcCommand::SubmitRun,
        &submit_payload(&workflow)?,
    )?;
    assert_eq!(
        accepted,
        IpcResponse::AcceptedRun {
            run_id: run().get()
        }
    );
    debug_err(ipc.tick_all())?;

    let listed = over_socket(
        &mut ipc,
        &mut resolver,
        IpcCommand::ListEvents,
        &IpcPayload::ListEvents {
            run_id: run(),
            from_sequence: 0,
        },
    )?;
    assert_eq!(listed, IpcResponse::Events { events: expected });
    Ok(())
}

#[test]
fn direct_api_and_in_process_dispatch_agree_on_list_events_suffixes() -> TestResult {
    let workflow = workflow()?;

    let mut direct = runtime()?;
    debug_err(direct.submit_direct(run(), workflow.clone()))?;
    debug_err(direct.tick_all())?;
    let full = direct_typed_trace(&direct, 0)?;
    let len = u64::try_from(full.len())?;
    assert!(len > 2);

    let mut ipc = runtime()?;
    let mut resolver = Resolver {
        workflow: workflow.clone(),
    };
    let accepted = in_process(
        &mut ipc,
        &mut resolver,
        IpcCommand::SubmitRun,
        &submit_payload(&workflow)?,
    )?;
    assert_eq!(
        accepted,
        IpcResponse::AcceptedRun {
            run_id: run().get()
        }
    );
    debug_err(ipc.tick_all())?;

    let past_end = len.checked_add(5).ok_or("sequence overflow")?;
    for from in [0, 1, len / 2, len, past_end] {
        let expected = direct_typed_trace(&direct, from)?;
        let listed = in_process(
            &mut ipc,
            &mut resolver,
            IpcCommand::ListEvents,
            &IpcPayload::ListEvents {
                run_id: run(),
                from_sequence: from,
            },
        )?;
        assert_eq!(
            listed,
            IpcResponse::Events { events: expected },
            "from_sequence {from}"
        );
    }
    Ok(())
}

#[test]
fn direct_api_and_ipc_both_refuse_list_events_for_unknown_run() -> TestResult {
    let workflow = workflow()?;

    let mut direct = runtime()?;
    debug_err(direct.submit_direct(run(), workflow.clone()))?;
    debug_err(direct.tick_all())?;
    assert!(direct.list_events(unknown_run()).is_err());

    let mut ipc = runtime()?;
    let mut resolver = Resolver { workflow };
    let response = in_process(
        &mut ipc,
        &mut resolver,
        IpcCommand::ListEvents,
        &IpcPayload::ListEvents {
            run_id: unknown_run(),
            from_sequence: 0,
        },
    )?;
    assert!(matches!(response, IpcResponse::RuntimeError { .. }));
    Ok(())
}
