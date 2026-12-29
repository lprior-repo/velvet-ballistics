#![forbid(unsafe_code)]

use super::dispatch::dispatch_command_with_resolver;
use super::trace::tests::chain_workflow;
use super::{IpcResponse, IpcServer, WorkflowResolutionError, WorkflowResolver};
use crate::{IpcCommand, IpcFrameHeader, IpcPayload, MaxPayloadBytes, SubmitRunPayload};
use std::io::Read;
use std::num::NonZeroUsize;
use std::time::Duration;
use vb_core::RunId;
use vb_core::action::ActionTicket;
use vb_core::ids::{ActionId, SeqNo, StepIdx};
use vb_core::manual_gate::{
    ApproverId, ApproverRole, GateDecision, GateDecisionInput, GateDigest, GateId,
};
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;

const ROWS: &str = include_str!("../../tests/fixtures/ipc_dispatch.txt");
const CANCEL_RUN: RunId = RunId::new(41);
const SUBMIT_RUN: RunId = RunId::new(71);
const SUBMIT_INLINE_RUN: RunId = RunId::new(72);

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Resolver(vb_core::workflow::CompiledWorkflow);

impl WorkflowResolver for Resolver {
    fn resolve_workflow(
        &mut self,
        digest: vb_core::WorkflowDigest,
    ) -> Result<vb_core::workflow::CompiledWorkflow, WorkflowResolutionError> {
        if self.0.digest() == digest {
            Ok(self.0.clone())
        } else {
            Err(WorkflowResolutionError::NotFound)
        }
    }
}

fn make_runtime() -> Result<Runtime, vb_runtime::RuntimeError> {
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Relaxed,
        step_budget_per_tick: 1,
        ..ShardConfig::default()
    };
    Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, config)
}

fn command(name: &str) -> Check<IpcCommand> {
    Ok(match name {
        "AnswerAsk" => IpcCommand::AnswerAsk,
        "CancelRun" => IpcCommand::CancelRun,
        "CompleteAction" => IpcCommand::CompleteAction,
        "DrainTrace" => IpcCommand::DrainTrace,
        "FailAction" => IpcCommand::FailAction,
        "Health" => IpcCommand::Health,
        "InspectPendingAsk" => IpcCommand::InspectPendingAsk,
        "InspectRun" => IpcCommand::InspectRun,
        "ListSetAside" => IpcCommand::ListSetAside,
        "CommandOutcome" => IpcCommand::CommandOutcome,
        "ListEventsWithStats" => IpcCommand::ListEventsWithStats,
        "ListEvents" => IpcCommand::ListEvents,
        "Shutdown" => IpcCommand::Shutdown,
        "SubmitBoundGateDecision" => IpcCommand::SubmitBoundGateDecision,
        "SubmitRun" => IpcCommand::SubmitRun,
        "SubmitRunInline" => IpcCommand::SubmitRunInline,
        "UnknownCommand" => IpcCommand::UnknownCommand(77),
        _ => return Err(format!("unknown model command {name}").into()),
    })
}

fn payload(command: &str, scenario: &str, digest: vb_core::WorkflowDigest) -> Check<Vec<u8>> {
    if scenario == "empty" {
        return Ok(Vec::new());
    }
    if scenario == "malformed" {
        return Ok(vec![0xff]);
    }
    let run = RunId::new(99);
    let ticket = || ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::new(1),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let payload = match command {
        "AnswerAsk" => IpcPayload::AnswerAskBound {
            run_id: run,
            ticket: 0,
            boundary_seq: 0,
            answer: postcard::to_allocvec(&vb_core::value::SlotValue::I64(7))?,
            taint: None,
        },
        "CancelRun" => IpcPayload::CancelRun { run_id: CANCEL_RUN },
        "CompleteAction" => IpcPayload::CompleteActionTicket {
            ticket: ticket(),
            output: Vec::new(),
        },
        "DrainTrace" => IpcPayload::DrainTrace {
            run_id: run,
            max_records: 1,
        },
        "FailAction" => IpcPayload::FailActionTicket {
            ticket: ticket(),
            error: Vec::new(),
        },
        "InspectPendingAsk" => IpcPayload::InspectPendingAsk { run_id: run },
        "InspectRun" => IpcPayload::InspectRun { run_id: run },
        "ListSetAside" => IpcPayload::ListSetAside {
            from_run: run,
            limit: 1,
        },
        "CommandOutcome" => IpcPayload::CommandOutcome {
            run_id: run,
            ticket: 42,
        },
        "ListEventsWithStats" => IpcPayload::ListEventsWithStats {
            run_id: run,
            from_sequence: 0,
        },
        "ListEvents" => IpcPayload::ListEvents {
            run_id: run,
            from_sequence: 0,
        },
        "Shutdown" => IpcPayload::Shutdown,
        "SubmitBoundGateDecision" => IpcPayload::SubmitBoundGateDecision {
            run_id: run,
            input: GateDecisionInput {
                gate: GateId::new(1),
                decision: GateDecision::Approve,
                approver: ApproverId::new(String::from("approver"))
                    .ok_or_else(|| std::io::Error::other("invalid approver fixture"))?,
                approver_role: ApproverRole::new(String::from("operator"))
                    .ok_or_else(|| std::io::Error::other("invalid role fixture"))?,
                requester: ApproverId::new(String::from("requester"))
                    .ok_or_else(|| std::io::Error::other("invalid requester fixture"))?,
                reason: None,
                evidence_shown: false,
                evidence_bundle_digest: GateDigest::ZERO,
                delegated_to: None,
                break_glass_justification: None,
                decided_at_ms: 0,
            },
        },
        "Health" => IpcPayload::Health,
        "SubmitRun" | "SubmitRunInline" => {
            let run_id = if command == "SubmitRun" {
                SUBMIT_RUN
            } else {
                SUBMIT_INLINE_RUN
            };
            let submission = SubmitRunPayload {
                run_id,
                workflow: digest,
                input: Vec::new(),
            };
            if (command == "SubmitRun") != (scenario == "mismatch") {
                IpcPayload::SubmitRun(submission)
            } else {
                IpcPayload::SubmitRunInline(submission)
            }
        }
        _ => return Err(format!("unbound payload {command}/{scenario}").into()),
    };
    Ok(postcard::to_allocvec(&payload)?)
}

fn expected_response(code: &str) -> Check<IpcResponse> {
    Ok(match code {
        "BadRequest" => IpcResponse::BadRequest,
        "Healthy" => IpcResponse::Healthy,
        "ShuttingDown" => IpcResponse::ShuttingDown,
        "EmptySetAside" => IpcResponse::SetAside {
            entries: Vec::new(),
            waiting: 0,
            total: 0,
            more: false,
        },
        "UnknownOutcome" => IpcResponse::CommandOutcome {
            outcome: crate::payloads::CommandOutcome::Unknown,
        },
        "NoPendingAsk" => IpcResponse::NoPendingAsk,
        "CommandPayloadMismatch" => IpcResponse::CommandPayloadMismatch,
        "WorkflowResolutionRequired" => IpcResponse::WorkflowResolutionRequired,
        "RuntimeErrorRunNotFound" => IpcResponse::RuntimeError {
            message: "run not found".into(),
        },
        "PayloadErrorDecode" => IpcResponse::PayloadError {
            diagnostic: 0x300d,
            message: "failed to decode IPC payload".into(),
        },
        other => IpcResponse::AcceptedRun {
            run_id: other
                .strip_prefix("AcceptedRun:")
                .ok_or("unknown reply")?
                .parse()?,
        },
    })
}

fn snapshot(runtime: &Runtime) -> (usize, usize) {
    let state = runtime.pending_boundary_snapshot(16);
    assert!(!state.truncated());
    assert_eq!(
        (
            state.pending_timer_count(),
            state.pending_action_count(),
            state.pending_ask_count()
        ),
        (0, 0, 0)
    );
    (state.command_queue_depth(), state.active_run_count())
}

fn socket_request(
    runtime: &mut Runtime,
    request: &IpcFrameHeader,
    payload: &[u8],
    mut resolver: Option<&mut dyn WorkflowResolver>,
) -> Check<(IpcResponse, &'static str)> {
    let path = crate::tests::temp_socket_path("ipc-dispatch");
    let mut server = IpcServer::bind(&path)?;
    let mut client = std::os::unix::net::UnixStream::connect(&path)?;
    crate::frame::write_frame(
        &mut client,
        request.command,
        0,
        request.correlation,
        payload,
    )?;
    client.set_nonblocking(true)?;
    let mut bytes = [0u8; 1024];
    let mut used = 0usize;
    for _ in 0..8 {
        let serving = server.poll_once_with_resolver(
            runtime,
            Some(Duration::from_millis(100)),
            super::borrow_workflow_resolver(&mut resolver),
        )?;
        let remaining = bytes.get_mut(used..).ok_or("invalid response offset")?;
        match client.read(remaining) {
            Ok(0) => return Err("early socket EOF".into()),
            Ok(n) => used = used.checked_add(n).ok_or("response offset overflow")?,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(e) => return Err(e.into()),
        }
        if used < crate::IPC_HEADER_LEN {
            continue;
        }
        let header = IpcFrameHeader::decode(
            bytes[..crate::IPC_HEADER_LEN].try_into()?,
            MaxPayloadBytes::DEFAULT,
        )?;
        check_assert_eq!(
            header,
            IpcFrameHeader::new(request.command, 0, request.correlation, header.payload_len)
        );
        let len = crate::IPC_HEADER_LEN
            .checked_add(usize::try_from(header.payload_len)?)
            .ok_or("response length overflow")?;
        if used < len {
            continue;
        }
        check_assert_eq!(used, len);
        let body = bytes
            .get(crate::IPC_HEADER_LEN..len)
            .ok_or("response payload exceeds buffer")?;
        let (response, rest) = postcard::take_from_bytes(body)?;
        check_condition!(rest.is_empty());
        return Ok((response, if serving { "Continue" } else { "Stopped" }));
    }
    Err("no response in eight poll turns".into())
}

#[test]
fn ipc_dispatch_replays_tlc_inputs() -> Check {
    let mut resolver = Resolver(chain_workflow()?);
    let mut seen = std::collections::BTreeSet::new();
    for (index, row) in ROWS.lines().enumerate() {
        let mut fields = row.split('|');
        let [
            Some(name),
            Some(_handler),
            Some(scenario),
            Some(path),
            Some(reply),
            Some(q0),
            Some(a0),
            Some(q1),
            Some(a1),
            Some(tick),
            Some(q2),
            Some(a2),
            Some(serve),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err(format!("invalid dispatch case: {row}").into());
        };
        check_condition!(seen.insert((name, scenario, path)), "{row}");
        let mut runtime = make_runtime()?;
        if scenario == "active" {
            runtime.submit_direct(CANCEL_RUN, resolver.0.clone())?;
            check_condition!(runtime.tick_all()?);
        }
        check_assert_eq!(snapshot(&runtime), (q0.parse()?, a0.parse()?), "{row}");
        let payload = payload(name, scenario, resolver.0.digest())?;
        let header = IpcFrameHeader::new(
            command(name)?,
            0,
            900 + u64::try_from(index)?,
            u32::try_from(payload.len())?,
        );
        let port: Option<&mut dyn WorkflowResolver> = if scenario == "resolved" {
            Some(&mut resolver)
        } else {
            None
        };
        let (response, serving) = match path {
            "socket" => socket_request(&mut runtime, &header, &payload, port)?,
            "direct" => (
                dispatch_command_with_resolver(&header, &payload, &mut runtime, port),
                "NA",
            ),
            _ => return Err(format!("unknown path: {row}").into()),
        };
        check_assert_eq!(response, expected_response(reply)?, "{row}");
        check_assert_eq!(serving, serve, "{row}");
        check_assert_eq!(snapshot(&runtime), (q1.parse()?, a1.parse()?), "{row}");
        check_assert_eq!(
            if runtime.tick_all()? {
                "Alive"
            } else {
                "Stopped"
            },
            tick,
            "{row}"
        );
        check_assert_eq!(snapshot(&runtime), (q2.parse()?, a2.parse()?), "{row}");
    }
    check_assert_eq!(seen.len(), 78);
    Ok(())
}
