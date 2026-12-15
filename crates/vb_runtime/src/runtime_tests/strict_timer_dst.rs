use super::*;
use crate::RuntimeResult;
use crate::journal::SharedRuntimeJournal;
use proptest::{prop_assert, prop_assert_ne};
use vb_storage::EventSeq;

// Reject only the follow-up batch. The triggering resolution is already durable.
#[derive(Clone, Copy)]
enum Refusal {
    Schedule,
    Finish,
}

struct RefuseBatch(StorageRuntimeJournal, Refusal);

impl RuntimeJournal for RefuseBatch {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.0.durability_profile()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.0.storage_journal()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.0.append(event)
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.0.append_admission_batch(events, seq, inputs)
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.0.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        for event in events {
            let operation = match (self.1, event) {
                (Refusal::Schedule, RuntimeJournalEvent::WaitScheduled { run, step })
                    if *run == TRACE_RUN && step.get() == 2 =>
                {
                    "refused_second_schedule"
                }
                (Refusal::Finish, RuntimeJournalEvent::RunFinished { run, .. })
                    if *run == TRACE_RUN =>
                {
                    "refused_finish"
                }
                _ => continue,
            };
            return Err(RuntimeError::UnsupportedOperation { operation });
        }
        self.0.append_sequenced_batch(events, seq)
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.0.probe()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    First,
    Refused,
    Second,
}

struct Prefix {
    rows: Vec<JournalEvent>,
    first: TimerEntry,
    pending: Option<TimerEntry>,
}

fn strict_runtime(port: SharedRuntimeJournal) -> TraceResult<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            ..runtime_config()
        },
        port,
    )?)
}

fn check_progress(runtime: &Runtime, pc: u16, executed: u64) -> TestCaseResult {
    let state = runtime.inspect_run_state(TRACE_RUN)?;
    prop_assert_eq!(
        (state.frame.pc(), state.frame.executed()),
        (StepIdx::new(pc), executed)
    );
    Ok(())
}

fn capture_prefix(path: &std::path::Path, cut: Cut) -> TraceResult<Prefix> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    let port: SharedRuntimeJournal = match cut {
        Cut::Refused => Arc::new(RefuseBatch(
            StorageRuntimeJournal::strict(db.clone()),
            Refusal::Schedule,
        )),
        _ => StorageRuntimeJournal::shared_strict(db.clone()),
    };
    let mut runtime = strict_runtime(port)?;
    let workflow = strict_workflow()?;
    vb_storage::submit_artifact_with_contracts(&db, &workflow, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_grants_and_contracts(
        TRACE_RUN,
        workflow,
        CapabilitySet::empty(),
        Box::default(),
    )?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    check_progress(&runtime, 1, 2)?;
    let (rows, generation) = strict_history(&db, b'1')?;
    let first = runtime.capture_timer_entry(TRACE_RUN)?;
    prop_assert_eq!(Some(first.generation), generation);
    if cut == Cut::First {
        return Ok(Prefix {
            rows,
            first,
            pending: Some(first),
        });
    }
    runtime.timer_entry_fired(first)?;
    if cut == Cut::Second {
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        check_progress(&runtime, 2, 3)?;
        let (rows, _) = strict_history(&db, b'2')?;
        return Ok(Prefix {
            rows,
            first,
            pending: Some(runtime.capture_timer_entry(TRACE_RUN)?),
        });
    }
    prop_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::UnsupportedOperation {
            operation: "refused_second_schedule"
        })
    );
    prop_assert_eq!(
        runtime.capture_timer_entry(TRACE_RUN),
        Err(RuntimeError::InvalidTimerFire)
    );
    check_progress(&runtime, 2, 2)?;
    let durable = db.events_for_run_full(TRACE_RUN)?;
    prop_assert!(
        matches!(durable.strip_prefix(rows.as_slice()),
            Some([JournalEvent::WaitResolvedEvent { run, step, attempt: 1, .. }])
                if *run == TRACE_RUN && step.get() == 1),
        "expected just the first resolution after the original prefix, got {durable:?}"
    );
    Ok(Prefix {
        rows: durable,
        first,
        pending: None,
    })
}

fn reopen(path: &std::path::Path, cut: Cut, at: Instant) -> TestCaseResult {
    let prefix = capture_prefix(path, cut)?;
    let db = Arc::new(FjallJournal::open(path, None)?);
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, prefix.rows.clone());
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    let product = runtime.recover_product(TRACE_RUN)?;
    prop_assert!(
        matches!(
            product,
            crate::recovery::RuntimeRecoveryProduct::Resumable(_)
        ),
        "cold recovery at {cut:?} returned {product:?}"
    );
    runtime.recover_and_resume(TRACE_RUN)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    if let Some(pending) = prefix.pending {
        prop_assert_eq!(runtime.capture_timer_entry(TRACE_RUN)?, pending);
        prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, prefix.rows.clone());
    }
    if cut == Cut::First {
        check_progress(&runtime, 1, 2)?;
        runtime.timer_entry_fired(prefix.first)?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
    }
    check_progress(&runtime, 2, 3)?;
    let (rows, generation) = strict_history(&db, b'2')?;
    prop_assert!(rows.starts_with(&prefix.rows));
    prop_assert!(
        !rows
            .iter()
            .any(|row| matches!(row, JournalEvent::RunResumed { .. })),
        "cold recovery added a manual resume"
    );
    let second = runtime.capture_timer_entry(TRACE_RUN)?;
    prop_assert_eq!(Some(second.generation), generation);
    prop_assert_eq!(
        (second.run, second.deadline, second.kind),
        (TRACE_RUN, at, PendingTimerKind::Wait)
    );
    prop_assert_ne!(second.generation, prefix.first.generation);
    prop_assert_eq!(
        runtime.timer_entry_fired(prefix.first),
        Err(RuntimeError::InvalidTimerFire)
    );
    prop_assert_eq!(runtime.capture_timer_entry(TRACE_RUN)?, second);
    prop_assert_eq!(db.events_for_run_full(TRACE_RUN)?, rows);
    prop_assert_eq!(runtime.counters_snapshot().runs_completed, 0);
    runtime.timer_entry_fired(second)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    strict_history(&db, b'0')?;
    let counters = runtime.counters_snapshot();
    prop_assert_eq!((counters.runs_completed, counters.runs_failed), (1, 0));
    prop_assert_eq!(
        runtime.timer_entry_fired(second),
        Err(RuntimeError::InvalidTimerFire)
    );
    Ok(())
}

fn cold_case(cut: Cut) -> TestCaseResult {
    let at = Instant::now();
    let dir = tempfile::tempdir()?;
    with_test_time(at, Some(1_000), || reopen(dir.path(), cut, at))?;
    dir.close()?;
    Ok(())
}

#[test]
fn strict_timer_dst_reopen_before_resolution() -> TestCaseResult {
    cold_case(Cut::First)
}

#[test]
fn strict_timer_dst_reopen_after_refusal() -> TestCaseResult {
    cold_case(Cut::Refused)
}

#[test]
fn strict_timer_dst_reopen_after_second_schedule() -> TestCaseResult {
    cold_case(Cut::Second)
}

#[test]
fn strict_timer_dst_rejects_invalid_resolution() -> TestCaseResult {
    use vb_storage::recovery::{
        RecoveryError, recover_runtime_frame_seed_from_events_with_workflow,
    };
    let workflow = strict_workflow()?;
    let dir = tempfile::tempdir()?;
    let prefix = with_test_time(Instant::now(), Some(1_000), || {
        capture_prefix(dir.path(), Cut::Refused)
    })?;
    let recover = |rows: &[JournalEvent]| {
        recover_runtime_frame_seed_from_events_with_workflow(rows, &workflow)
    };
    let valid = recover(&prefix.rows)?;
    prop_assert_eq!(valid.seed().pc, StepIdx::new(2));
    let next = EventSeq::new(u64::try_from(prefix.rows.len())?);
    let [
        before @ ..,
        JournalEvent::WaitScheduledEvent { seq: scheduled, .. },
        JournalEvent::WaitResolvedEvent {
            run,
            seq,
            step,
            attempt,
        },
    ] = prefix.rows.as_slice()
    else {
        return Err(TestCaseError::fail(
            "expected schedule followed by resolution",
        ));
    };
    let reject = |base: &[JournalEvent], run, seq, step, attempt| -> TestCaseResult {
        let mut bad = base.to_vec();
        bad.push(JournalEvent::WaitResolvedEvent {
            run,
            seq,
            step,
            attempt,
        });
        prop_assert!(
            matches!(recover(&bad), Err(RecoveryError::ReplayDivergence { .. })),
            "malformed resolution must fail closed, got history {bad:?}"
        );
        Ok(())
    };
    let Some((_, pending)) = prefix.rows.split_last() else {
        return Err(TestCaseError::fail("missing resolution"));
    };
    reject(pending, RunId::new(95), *seq, *step, *attempt)?;
    reject(pending, *run, *seq, StepIdx::new(2), *attempt)?;
    reject(pending, *run, *seq, *step, 0)?;
    reject(pending, *run, *seq, *step, 2)?;
    reject(pending, *run, next, *step, *attempt)?;
    prop_assert!(
        matches!(recover(before), Err(RecoveryError::ReplayDivergence { .. })),
        "a started wait without its schedule must fail closed"
    );
    reject(before, *run, *scheduled, *step, *attempt)?;
    reject(&prefix.rows, *run, next, *step, *attempt)
}

#[test]
fn strict_timer_dst_preserves_terminal_summaries() -> TestCaseResult {
    use vb_storage::recovery::{
        RecoveryTerminalState as Terminal, recover_runtime_frame_seed_from_events_with_workflow,
    };
    let workflow = strict_workflow()?;
    let dir = tempfile::tempdir()?;
    let prefix = with_test_time(Instant::now(), Some(1_000), || {
        capture_prefix(dir.path(), Cut::First)
    })?;
    let run = TRACE_RUN;
    let seq = EventSeq::new(u64::try_from(prefix.rows.len())?);
    for (row, terminal) in [
        (
            JournalEvent::RunCancelled {
                run,
                seq,
                attempt: 1,
                reason: None,
            },
            Terminal::Cancelled,
        ),
        (
            JournalEvent::RunKilled {
                run,
                seq,
                attempt: 1,
            },
            Terminal::Killed,
        ),
        (
            JournalEvent::RunFailedEvent {
                run,
                seq,
                attempt: 1,
            },
            Terminal::Failed,
        ),
    ] {
        let mut rows = prefix.rows.clone();
        rows.push(row);
        let recovered = recover_runtime_frame_seed_from_events_with_workflow(&rows, &workflow)?;
        prop_assert_eq!(recovered.summary().terminal, Some(terminal));
        let capture = rows
            .iter_mut()
            .find_map(|row| match row {
                JournalEvent::SlotWrittenEvent { value, .. } => value.as_mut(),
                _ => None,
            })
            .ok_or_else(|| TestCaseError::fail("missing captured slot"))?;
        capture.clear();
        let summary = recover_runtime_frame_seed_from_events_with_workflow(&rows, &workflow)?;
        prop_assert_eq!(summary.summary().terminal, Some(terminal));
        prop_assert!(summary.seed().unsupported.slot_values);
    }
    Ok(())
}

fn ask_then_wait() -> TraceResult<CompiledWorkflow> {
    let mut parts = ask_without_timeout_workflow()
        .ok_or_else(|| TestCaseError::fail("untimed Ask fixture"))?
        .to_parts();
    let [prompt, ask, resume, _] = parts.nodes.as_ref() else {
        return Err(TestCaseError::fail(
            "expected prompt, Ask, AskResume and Finish",
        ));
    };
    let answer = SlotIdx::new(1);
    parts.nodes = Box::from([
        prompt.clone(),
        ask.clone(),
        resume.clone(),
        node(
            StepIdx::new(3),
            CompiledNodeKind::WaitUntil {
                deadline_slot: answer,
            },
            None,
            Some(StepIdx::new(4)),
        ),
        node(
            StepIdx::new(4),
            CompiledNodeKind::Finish { result: answer },
            None,
            None,
        ),
    ]);
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

#[test]
fn strict_timer_dst_rejects_nonnumeric_ask_deadline() -> TestCaseResult {
    use vb_storage::recovery::{RecoveryError, complete_scalar::replay_complete_scalar};
    let workflow = ask_then_wait()?;
    let answer = SlotIdx::new(1);
    let mut rows = with_test_time(Instant::now(), Some(1_000), || -> TraceResult<_> {
        let dir = tempfile::tempdir()?;
        let db = Arc::new(FjallJournal::open(dir.path(), None)?);
        let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
        vb_storage::submit_artifact_with_contracts(&db, &workflow, RuntimePolicy::Strict, &[])?;
        runtime.submit_direct_with_grants_and_contracts(
            TRACE_RUN,
            workflow.clone(),
            CapabilitySet::empty(),
            Box::default(),
        )?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        let ticket = runtime
            .lookup_pending_ask_ticket(TRACE_RUN, StepIdx::new(1))
            .ok_or_else(|| TestCaseError::fail("missing Ask ticket"))?;
        let value = SlotValue::I64(1_000);
        runtime.answer_ask(AskAnswer {
            ticket,
            answer_slot: answer,
            value,
            taint: Taint::Clean,
            encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
        })?;
        prop_assert_eq!(runtime.tick_all(), Ok(true));
        check_progress(&runtime, 3, 4)?;
        Ok(db.events_for_run_full(TRACE_RUN)?)
    })?;
    let wait = StepIdx::new(3);
    let valid = replay_complete_scalar(&rows, &workflow)?
        .ok_or_else(|| TestCaseError::fail("numeric Ask deadline skipped scalar replay"))?
        .into_frame();
    prop_assert_eq!((valid.pc(), valid.executed()), (wait, 4));
    // Keep the workflow and all schedule evidence intact. Only the dynamic
    // answer changes, so replay must reject it when validating the deadline.
    let value = rows
        .iter_mut()
        .find_map(|event| match event {
            JournalEvent::SlotWrittenEvent { slot, value, .. } if *slot == answer => value.as_mut(),
            _ => None,
        })
        .ok_or_else(|| TestCaseError::fail("missing captured answer"))?;
    *value = postcard::to_allocvec(&SlotValue::Bool(true))?;
    let Err(RecoveryError::ReplayDivergence { step, detail }) =
        replay_complete_scalar(&rows, &workflow)
    else {
        return Err(TestCaseError::fail(
            "expected rejection of a boolean deadline",
        ));
    };
    prop_assert_eq!(step, wait);
    prop_assert!(
        detail.contains("deadline") && detail.contains("boolean"),
        "{}",
        detail
    );
    Ok(())
}

mod strict_timer_recovery {
    include!("strict_timer_recovery.rs");
}
