use super::super::{IpcServiceError, startup_recovery_tests::startup_contract};
use super::*;
use vb_core::{ActionTicket, CapabilitySet, Taint, manual_gate::*};
use vb_ipc::{IpcActionOutputPayload, IpcCommand, IpcPayload};
use vb_storage::JournalEvent;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Receipt<'a> {
    response: &'a str,
    before: usize,
    after: usize,
}

pub(super) struct Expected<'a> {
    pub(super) admissions: [Receipt<'a>; 2],
    pub(super) terminal: [&'a str; 3],
}

pub(super) fn receive(
    session: &mut RestartSession,
    run: RunId,
    cmd: IpcCommand,
    bytes: &[u8],
) -> TestResult<Receipt<'static>> {
    let prefix = session.service.journal.events_for_run_full(run)?;
    let before = session.runtime.pending_boundary_snapshot(2);
    let (response, alive) = session.request_with_turn::<IpcResponse>(cmd, 7, bytes, |s| {
        Ok(s.server
            .poll_once(&mut s.runtime, Some(Duration::from_millis(5)))?)
    })?;
    check_condition!(alive);
    let response = match response {
        IpcResponse::AcceptedRun { run_id } if run_id == run.get() => "Ack",
        IpcResponse::BadRequest => "Refuse",
        other => return Err(format!("unexpected delivery response {other:?}").into()),
    };
    let after = session.runtime.pending_boundary_snapshot(2);
    let ([old], [new]) = (before.shards(), after.shards()) else {
        return Err("authority replay requires one shard".into());
    };
    check_condition!(!before.truncated() && !after.truncated());
    check_assert_eq!(new.pending_actions(), old.pending_actions());
    check_assert_eq!(new.pending_asks(), old.pending_asks());
    check_assert_eq!(session.service.journal.events_for_run_full(run)?, prefix);
    Ok(Receipt {
        response,
        before: before.command_queue_depth(),
        after: after.command_queue_depth(),
    })
}

fn pending_action(session: &mut RestartSession, run: RunId) -> TestResult<(ActionTicket, SlotIdx)> {
    let action = vb_core::ActionId::new(1);
    let workflow = vb_compile::compile_workflow(b"version: velvet-ballistics/v1\nname: authority\nwhen: {manual: {}}\ninputs: {seed: {is: number, min: 0, max: 100}}\nsteps:\n  - id: prepare\n    do: {action: '0', input: '$input.seed'}\n  - id: gated\n    do: {action: '1', input: '$step.prepare'}\n  - id: done\n    finish: {result: '$step.gated'}\n")?;
    let input = workflow.input_slots().first().ok_or("missing seed")?.slot;
    let output = |i| {
        workflow
            .node(StepIdx::new(i))
            .and_then(|n| n.output.slot())
            .ok_or("missing action output")
    };
    let (first_output, gated_output) = (output(0)?, output(1)?);
    session.runtime.configure_live_policy(
        vb_core::policy::PolicyDigest::from_bytes([4; 32]),
        vb_core::policy::PolicyRule {
            action,
            code: vb_core::policy::DecisionCode::Allowed,
        },
    )?;
    let contracts = Box::from([
        startup_contract()?,
        vb_core::ActionContract {
            id: action,
            name: vb_core::action::ActionName::new("gated-action")?,
            ..startup_contract()?
        },
    ]);
    vb_storage::submit_artifact_with_contracts(
        &session.service.journal,
        &workflow,
        vb_core::RuntimePolicy::Strict,
        &contracts,
    )?;
    session
        .runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(input, SlotValue::I64(7))]),
            CapabilitySet::empty(),
            contracts,
        )?;
    for _ in 0..8 {
        check_condition!(session.turn()?);
        if let Some(t) = session.runtime.lookup_pending_action_ticket(run, 1) {
            check_assert_eq!(t.action, action);
            return Ok((t, gated_output));
        }
        if let Some(t) = session.runtime.lookup_pending_action_ticket(run, 0) {
            let value = SlotValue::I64(7);
            session.runtime.complete_action_with_output(
                t,
                vb_core::action::ActionOutputReady {
                    output_slot: first_output,
                    value,
                    taint: Taint::Clean,
                    encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
                },
            )?;
        }
    }
    Err("Do failed to reach pending boundary".into())
}

fn queue_gate(session: &RestartSession, t: ActionTicket) -> TestResult {
    let state = session.runtime.inspect_run_state(t.run)?;
    let admission = state.admission.as_ref().ok_or("missing admission")?;
    let vb_storage::RunInputBinding::Digest(input) = admission.input_digest() else {
        return Err("unbound inputs".into());
    };
    let vb_storage::RunPolicyPin::Pinned(pin) = admission.policy_pin() else {
        return Err("unpinned policy".into());
    };
    let gate = BoundManualGate {
        gate: ManualGate {
            id: GateId::new(99),
            run: t.run,
            action: t.action,
            risk: RiskClass::High,
            compensatable: false,
            required_role: ApproverRole::new("operator".into()).ok_or("invalid role")?,
            separation_of_duties: SeparationOfDuties::DistinctFromRequester,
            evidence_bundle_digest: GateDigest::from_bytes([1; 32]),
            prompt_digest: GateDigest::from_bytes([2; 32]),
            timeout_ms: 5000,
            escalation_policy_digest: GateDigest::from_bytes([3; 32]),
            break_glass_allowed: false,
            approval_reason_required: true,
        },
        binding: GateBinding {
            artifact_digest: GateDigest::from_bytes(admission.artifact_digest().as_bytes()),
            policy_digest: GateDigest::from_bytes(pin.as_bytes()),
            input_digest: GateDigest::from_bytes(input.as_bytes()),
            attempt: t.run_attempt,
        },
    };
    session.runtime.open_bound_gate(
        t.run,
        gate,
        1,
        ApproverId::new("requester".into()).ok_or("invalid requester")?,
    )?;
    Ok(())
}

fn send_result(
    s: &mut RestartSession,
    kind: &str,
    t: ActionTicket,
    output_slot: SlotIdx,
    value: i64,
) -> TestResult<Receipt<'static>> {
    let (cmd, payload) = match kind {
        "Complete" => (
            IpcCommand::CompleteAction,
            IpcPayload::CompleteActionTicket {
                ticket: t,
                output: postcard::to_allocvec(&IpcActionOutputPayload {
                    output_slot,
                    value: SlotValue::I64(value),
                    taint: Taint::Clean,
                })?,
            },
        ),
        "Fail" => (
            IpcCommand::FailAction,
            IpcPayload::FailActionTicket {
                ticket: t,
                error: vec![1],
            },
        ),
        _ => return Err("unknown result type".into()),
    };
    receive(s, t.run, cmd, &postcard::to_allocvec(&payload)?)
}

fn drain(s: &mut RestartSession, order: &str, run: RunId) -> TestResult<&'static str> {
    if order == "StorageFault" {
        let seq = vb_storage::EventSeq::new(u64::try_from(
            s.service.journal.events_for_run_full(run)?.len(),
        )?);
        s.service
            .journal
            .append_strict(&JournalEvent::StepStarted {
                run,
                seq,
                step: StepIdx::ZERO,
                attempt: 1,
            })?;
        let result = s.service.turn(
            &mut s.server,
            &mut s.runtime,
            &mut s.resolver,
            Some(Duration::ZERO),
        );
        check_condition!(
            matches!(result,Err(IpcServiceError::Runtime(vb_runtime::RuntimeError::StorageJournalAppend { ref source })) if matches!(source.as_ref(),vb_storage::JournalError::DuplicateEvent {run: r,seq: n} if *r == run && *n == seq)),
            "{result:?}"
        );
        return Ok("Fatal");
    }
    for _ in 0..4 {
        check_condition!(s.turn()?);
    }
    check_assert_eq!(
        s.request(IpcCommand::Health, 8, &[])?,
        (IpcResponse::Healthy, true)
    );
    Ok("Healthy")
}

fn replay_result(
    first: &str,
    second: &str,
    order: &str,
    expected: Expected<'_>,
    effects: [&str; 4],
) -> TestResult {
    let dir = tempfile::tempdir()?;
    let run = RunId::new(84);
    let mut s = RestartSession::open(&dir.path().join("j"), &dir.path().join("s"))?;
    if order == "StorageFault" {
        s.runtime = vb_runtime::runtime::Runtime::new(
            NonZeroUsize::MIN,
            Default::default(),
            vb_runtime::journal::StorageRuntimeJournal::shared_strict(s.service.journal.clone()),
        )?;
    }
    let (t, output) = pending_action(&mut s, run)?;
    let prefix = s.service.journal.events_for_run_full(run)?;
    if matches!(order, "GateBefore" | "GateQueued") {
        queue_gate(&s, t)?;
    }
    match order {
        "CancelQueued" => s.runtime.cancel_run(run)?,
        "KillQueued" => s.runtime.kill_run(run)?,
        _ => {}
    }
    if order == "GateBefore" {
        check_condition!(s.turn()?);
    }
    let a1 = send_result(&mut s, first, t, output, 42)?;
    if matches!(order, "Late" | "CancelQueued" | "KillQueued" | "GateQueued") {
        check_condition!(s.turn()?);
    }
    let a2 = send_result(&mut s, second, t, output, 777)?;
    check_assert_eq!([a1, a2], expected.admissions, "{first}/{second}/{order}");
    let health = drain(&mut s, order, run)?;
    let all = s.service.journal.events_for_run_full(run)?;
    let suffix = all
        .strip_prefix(prefix.as_slice())
        .ok_or("changed dispatch prefix")?;
    let mut observed = ["-"; 4];
    let mut outcome = "None";
    for (index, event) in suffix.iter().enumerate() {
        check_assert_eq!(event.run_id(), run);
        check_assert_eq!(
            event.seq().get(),
            u64::try_from(
                prefix
                    .len()
                    .checked_add(index)
                    .ok_or("effect sequence overflow")?
            )?
        );
        let effect = observed
            .get_mut(index)
            .ok_or("unexpected extra durable effect")?;
        *effect = match event {
            JournalEvent::ActionCompletedEnvelope {
                ticket,
                value,
                output: slot,
                taint,
                encoded_len,
                value_digest,
                action_abi_digest,
                outcome: vb_storage::DurableActionOutcome::Ready,
                ..
            } => {
                let Some(JournalEvent::ActionScheduledTicket {
                    ticket: scheduled,
                    action_abi_digest: abi,
                    ..
                }) = prefix.last()
                else {
                    return Err("missing scheduled ticket".into());
                };
                check_assert_eq!(
                    (*scheduled, *ticket, *slot, *taint),
                    (t, t, output, Taint::Clean)
                );
                check_assert_eq!(action_abi_digest, abi);
                check_assert_eq!(value, &postcard::to_allocvec(&SlotValue::I64(42))?);
                check_assert_eq!(*encoded_len, u32::try_from(value.len())?);
                check_assert_eq!(value_digest, blake3::hash(value).as_bytes());
                outcome = "Complete";
                outcome
            }
            JournalEvent::ActionFailedEvent {
                run: r,
                step,
                action,
                attempt,
                ..
            } => {
                check_assert_eq!(
                    (*r, *step, *action, *attempt),
                    (run, t.step, t.action, t.attempt)
                );
                outcome = "Fail";
                outcome
            }
            JournalEvent::ActionAbandoned { ticket, .. } => {
                check_assert_eq!(*ticket, t);
                let report = crate::commands_incident::build_incident_report("84", suffix);
                let [effect] = report.side_effects.as_slice() else {
                    return Err("expected exactly one abandoned effect".into());
                };
                check_assert_eq!(effect["step"], t.step.get());
                check_assert_eq!(effect["action"], t.action.get());
                check_assert_eq!(effect["certainty"], "unknown");
                outcome = "Unknown";
                "Abandoned"
            }
            JournalEvent::RunFailedEvent { attempt: 1, .. } => "RunFailed",
            JournalEvent::RetryCheckpoint {
                step,
                attempt: 2,
                seq,
                payload,
                payload_digest,
                ..
            } if *step == t.step => {
                check_assert_eq!(payload_digest, blake3::hash(payload).as_bytes());
                let record = vb_runtime::run_checkpoint::decode_checkpoint_payload(payload)?;
                check_assert_eq!(
                    (record.run_id, record.retry_step, record.run_attempt.get()),
                    (run, t.step, 2)
                );
                check_assert_eq!(record.prior_seq.checked_add(1), Some(seq.get()));
                "RetryCheckpoint"
            }
            JournalEvent::RunCancelled { attempt: 1, .. } => "Cancelled",
            JournalEvent::RunKilled { attempt: 1, .. } => "Killed",
            JournalEvent::GateOpenedBoundEvent { .. } => "GateOpened",
            JournalEvent::StepStarted {
                step: StepIdx::ZERO,
                attempt: 1,
                ..
            } => "Collision",
            JournalEvent::StepStarted {
                step, attempt: 1, ..
            } if step.get() == 2 => "StartFinish",
            JournalEvent::StepSucceeded {
                step,
                output: SlotIdx::ZERO,
                ..
            } if step.get() == 2 => "SucceedFinish",
            JournalEvent::RunFinished {
                result, attempt: 1, ..
            } if *result == output => "Finished",
            other => return Err(format!("unexpected durable effect {other:?}").into()),
        };
    }
    check_assert_eq!(observed, effects);
    if outcome == "Fail" {
        let trace = s.runtime.drain_trace();
        let mut failures = trace.iter().filter(|event| {
            matches!(
                event,
                vb_runtime::trace::TraceEvent::ActionFailed { .. }
                    | vb_runtime::trace::TraceEvent::RunFailed { .. }
            )
        });
        check_condition!(
            matches!(failures.next(), Some(vb_runtime::trace::TraceEvent::ActionFailed {
            run: id, step, code: vb_core::action::ActionFailureCode::Unknown
        }) if *id == run && *step == t.step)
        );
        check_condition!(
            matches!(failures.next(), Some(vb_runtime::trace::TraceEvent::RunFailed { run: id }) if *id == run)
        );
        check_condition!(failures.next().is_none());
    }
    let boundary = match s
        .runtime
        .lookup_pending_action_ticket(run, u64::from(t.step.get()))
    {
        None => "0",
        Some(pending) if pending == t => "1",
        Some(_) => return Err("ticket replaced".into()),
    };
    check_assert_eq!(
        [outcome, boundary, health],
        expected.terminal,
        "{first}/{second}/{order}"
    );
    if matches!(order, "CancelQueued" | "KillQueued") {
        check_assert_eq!(
            s.runtime.recover_product(run)?.cannot_resume_reason(),
            Some("terminal_state")
        );
        check_assert_eq!(s.service.journal.events_for_run_full(run)?, all);
    }
    Ok(())
}

#[test]
fn ipc_authority_replays_all_tlc_service_decisions() -> TestResult {
    let mut seen = std::collections::BTreeSet::new();
    for row in include_str!("../../tests/fixtures/ipc_authority.tsv").lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [
            first,
            second,
            order,
            a,
            b,
            outcome,
            pending,
            service,
            pre1,
            post1,
            pre2,
            post2,
            e1,
            e2,
            e3,
            e4,
        ] = fields.as_slice()
        else {
            return Err(format!("invalid TLC row {row}").into());
        };
        check_condition!(seen.insert((*first, *second, *order)));
        let expected = Expected {
            admissions: [
                Receipt {
                    response: a,
                    before: pre1.parse()?,
                    after: post1.parse()?,
                },
                Receipt {
                    response: b,
                    before: pre2.parse()?,
                    after: post2.parse()?,
                },
            ],
            terminal: [*outcome, *pending, *service],
        };
        let effects = [*e1, *e2, *e3, *e4];
        if *first == "Ask" {
            check_assert_eq!(effects, ["Ask", "-", "-", "-"]);
            super::ask_boundary::replay_ask_row(second, order, expected)?;
        } else {
            replay_result(first, second, order, expected, effects)
                .map_err(|err| format!("{first}/{second}/{order}: {err}"))?;
        }
    }
    check_assert_eq!(seen.len(), 32);
    Ok(())
}
