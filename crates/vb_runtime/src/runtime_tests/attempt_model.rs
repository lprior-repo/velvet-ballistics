use crate::journal::StorageRuntimeJournal;
use crate::shard::{RunState, helpers};
use vb_core::action::compute_action_idempotency_key;
use vb_core::workflow::CompiledRetryPolicy;
use vb_storage::{FjallJournal, JournalEvent as J};

const ROWS: &str = include_str!("../../tests/fixtures/attempt_tracking.txt");
const ACTION: ActionId = ActionId::new(0);
type Case<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn workflow(two_steps: bool) -> Case<vb_core::CompiledWorkflow> {
    let mut parts = action_then_finish_workflow()
        .ok_or("missing action workflow")?
        .to_parts();
    let mut nodes = Vec::new();
    let count = if two_steps { 2 } else { 1 };
    for index in 0..count {
        let mut step = vb_core::workflow::node(
            StepIdx::new(index),
            CompiledNodeKind::Do {
                action: ACTION,
                input: SlotIdx::ZERO,
            },
            Some(SlotIdx::new(index + 1)),
            Some(StepIdx::new(index + 1)),
        );
        step.retry = Some(CompiledRetryPolicy {
            max_attempts: 3,
            delay_ms: 0,
        });
        nodes.push(step);
    }
    nodes.push(vb_core::workflow::node(
        StepIdx::new(count),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(count),
        },
        None,
        None,
    ));
    parts.nodes = nodes.into_boxed_slice();
    parts.slot_count = count + 1;
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn address(input: &str) -> Case<(usize, usize, u16)> {
    let [
        _,
        run @ b'1'..=b'2',
        step @ b'1'..=b'2',
        b'1',
        n @ b'1'..=b'3',
    ] = input.as_bytes()
    else {
        return Err(input.to_owned().into());
    };
    Ok((
        usize::from(run - b'1'),
        usize::from(step - b'1'),
        u16::from(n - b'0'),
    ))
}

fn counters(code: &str) -> Case<[u16; 4]> {
    let bytes: &[u8; 4] = code.as_bytes().try_into()?;
    check_condition!(bytes.iter().all(|b| (b'0'..=b'3').contains(b)));
    Ok(bytes.map(|b| u16::from(b - b'0')))
}

fn schedule(state: &mut RunState, request: ActionTicket, goes_on: bool) -> Case<u16> {
    let ticket = helpers::schedule_call(state, request, goes_on)?;
    check_assert_eq!(
        ticket,
        ActionTicket {
            attempt: state.action_attempts[ticket.step.as_usize()],
            ..request
        }
    );
    Ok(ticket.attempt)
}

fn replay(row: &str, workflow: &vb_core::CompiledWorkflow) -> Case {
    let [source, command, outcome, target]: [&str; 4] = row
        .split('|')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| row)?;
    let [history, old, live, _]: [&str; 4] = source
        .split('!')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| row)?;
    let (owner, address, attempt) = address(command)?;
    let key = owner * 2 + address;
    let mut attempts = counters(old)?;
    let mut pending = counters(live)?;
    let run = RunId::new(u64::try_from(owner)? + 1);
    let step = StepIdx::new(u16::try_from(address)?);
    let mut state = helpers::make_run_state(workflow.clone(), run).ok_or("attempt state")?;
    let from = owner * 2;
    state.action_attempts[..2].copy_from_slice(&attempts[from..from + 2]);
    state.frame.set_pc(step)?;
    let ticket = ActionTicket {
        run,
        step,
        action: ACTION,
        seq: SeqNo::ZERO,
        run_attempt: 1,
        attempt,
        capacity: 3,
        fencing_token: 1,
        idempotency_key: compute_action_idempotency_key(run, 1, SeqNo::ZERO, ACTION),
    };
    let mut journal = history.to_owned();
    let mut refused = "0";
    let mut append = |event: &str| {
        if !journal.is_empty() {
            journal.push('.');
        }
        journal.push_str(event);
    };
    let scheduled = |n| format!("S{}{}1{n}", owner + 1, address + 1);
    let result = match command.as_bytes()[0] {
        b'S' => {
            check_assert_eq!(&pending[from..from + 2], &[0, 0]);
            check_assert_eq!(attempt, 1);
            pending[key] = schedule(&mut state, ticket, false)?;
            append(&scheduled(pending[key]));
            "S"
        }
        b'C' => {
            check_assert_ne!(pending[key], 0);
            state.frame.mark_running(step)?;
            match helpers::validate_action_completion(&state, ticket) {
                Ok(()) => {
                    check_assert_eq!(pending[key], attempt);
                    let slot = helpers::action_output_slot(&state, step)?;
                    state
                        .frame
                        .write_slot_with_taint(slot, SlotValue::I64(41), Taint::Clean)?;
                    state.frame.mark_succeeded(step)?;
                    helpers::advance_after_action_completion(&mut state, step)?;
                    check_assert_eq!(state.frame.pc().get(), step.get() + 1);
                    check_assert_eq!(
                        state.frame.read_slot(SlotIdx::new(step.get() + 1))?,
                        &SlotValue::I64(41)
                    );
                    pending[key] = 0;
                    append(command);
                    "A"
                }
                Err(RuntimeError::StaleAttempt { incoming, current })
                    if incoming == attempt && current == pending[key] && incoming < current =>
                {
                    refused = command;
                    "R"
                }
                other => return Err(format!("{row}: {other:?}").into()),
            }
        }
        b'F' => {
            check_assert_eq!(pending[key], attempt);
            state.frame.mark_running(step)?;
            let policy = helpers::retry_policy_after_action(&state, step)?;
            let retry = helpers::record_retry_attempt(&mut state, ticket, policy)?;
            append(command);
            if retry {
                pending[key] = schedule(
                    &mut state,
                    ActionTicket {
                        attempt: 1,
                        ..ticket
                    },
                    true,
                )?;
                append(&scheduled(pending[key]));
                "Y"
            } else {
                pending[key] = 0;
                "X"
            }
        }
        _ => return Err(row.to_owned().into()),
    };
    attempts[from..from + 2].copy_from_slice(&state.action_attempts[..2]);
    let code = |values: [u16; 4]| values.iter().map(u16::to_string).collect::<String>();
    check_assert_eq!(result, outcome, "{row}");
    check_assert_eq!(
        format!("{journal}!{}!{}!{refused}", code(attempts), code(pending)),
        target,
        "{row}"
    );
    Ok(())
}

include!("dispatch_cuts.rs");

fn open_runtime(port: crate::journal::SharedRuntimeJournal) -> Case<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Journaled,
            ..runtime_config()
        },
        port,
    )?)
}

fn submit(db: &FjallJournal, runtime: &Runtime, run: RunId) -> Case {
    let workflow = workflow(false)?;
    let contracts: Box<[ActionContract]> = Box::from([ActionContract {
        required_capabilities: Box::default(),
        ..action_contract(ACTION, 1, 1)
    }]);
    vb_storage::submit_artifact_with_contracts(
        db,
        &workflow,
        RuntimePolicy::Journaled,
        &contracts,
    )?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(7))]),
        CapabilitySet::empty(),
        contracts,
    )?;
    Ok(())
}

fn strict_history() -> Case {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut runtime = open_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    let run = RunId::new(1);
    submit(&db, &runtime, run)?;
    check_condition!(runtime.tick_all()?);
    let first = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("no first ticket")?;
    check_assert_eq!((first.attempt, first.capacity), (1, 3));
    let before = db.events_for_run_full(run)?;
    runtime.fail_action(first, ActionFailureCode::Timeout.into())?;
    check_condition!(runtime.tick_all()?);
    let current = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or("no retry ticket")?;
    check_condition!(current.fencing_token > first.fencing_token);
    check_assert_eq!(
        current,
        ActionTicket {
            attempt: 2,
            fencing_token: current.fencing_token,
            ..first
        }
    );
    let retry = db.events_for_run_full(run)?;
    check_condition!(matches!(retry.strip_prefix(before.as_slice()), Some([
        J::ActionFailedEvent { step: StepIdx::ZERO, action: ACTION, attempt: 1, .. },
        J::StepStarted { step: StepIdx::ZERO, attempt: 1, .. },
        J::ActionScheduledTicket { ticket, .. },
    ]) if *ticket == current));
    let value = SlotValue::I64(41);
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len: encoded_len(&value),
    };
    let state = runtime.inspect_run_state(run)?.clone();
    let trace = runtime.list_events(run)?;
    check_assert_eq!(
        runtime.complete_action_from_ipc(first, output),
        Err(RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2
        })
    );
    check_assert_eq!(runtime.inspect_run_state(run)?, &state);
    check_assert_eq!(runtime.lookup_pending_action_ticket(run, 0), Some(current));
    check_assert_eq!(runtime.list_events(run)?, trace);
    check_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 0);
    check_assert_eq!(db.events_for_run_full(run)?, retry);
    runtime.complete_action_with_output(current, output)?;
    check_condition!(runtime.tick_all()?);
    let complete = db.events_for_run_full(run)?;
    let payload = postcard::to_allocvec(&value)?;
    check_condition!(matches!(complete.strip_prefix(retry.as_slice()), Some([
        J::ActionCompletedEnvelope { ticket, value, output, value_digest, taint: Taint::Clean, .. },
        J::StepStarted { step, .. }, J::StepSucceeded { step: succeeded, .. }, J::RunFinished { result, .. },
    ]) if *ticket == current && *output == SlotIdx::new(1) && *value == payload && value_digest == blake3::hash(&payload).as_bytes() && *step == StepIdx::new(1) && step == succeeded && output == result));
    check_assert_eq!(runtime.lookup_pending_action_ticket(run, 0), None);
    drop(runtime);
    crate::runtime::power::lose(dir.path(), db)?;
    let reopened = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(reopened.events_for_run_full(run)?, complete);
    Ok(())
}

#[test]
fn attempt_model_replays_tlc_attempts() -> Case {
    let workflow = workflow(true)?;
    let mut previous = None;
    let mut count = 0;
    for line in ROWS.lines() {
        check_condition!(previous.is_none_or(|old| old < line));
        previous = Some(line);
        replay(line, &workflow)?;
        count += 1;
    }
    check_assert_eq!(count, 3100);
    strict_history()
}
