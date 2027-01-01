#![forbid(unsafe_code)]

use std::{num::NonZeroUsize, path::Path, sync::Arc};
use vb_core::{CapabilitySet, RunId, RuntimePolicy, SlotValue, Taint};
use vb_runtime::{
    RuntimeError,
    journal::{SharedRuntimeJournal, StorageRuntimeJournal},
    runtime::Runtime,
    shard::ShardConfig,
};
use vb_storage::{FjallJournal, JournalEvent};

#[path = "runtime_strict_resume_crash_prefix/corruption.rs"]
mod corruption;
#[path = "runtime_strict_resume_crash_prefix/cut.rs"]
mod cut;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(47241);
const SOURCE: &str = "version: velvet-ballistics/v1
name: strict_resume_prefix
when: {manual: {}}
steps:
  - id: seed
    set: {output: seed, value: 'INPUT'}
  - id: work
    do: {action: '0', input: '$seed'}
";
const DIRECT: &str = "  - id: done
    finish: {result: '$step.work'}
";
// A separate write after recovery witnesses the restored value and taint.
const COPY: &str = "  - id: copied
    set: {output: copied, value: '$step.work'}
  - id: done
    finish: {result: '$step.copied'}
";

fn runtime(journal: SharedRuntimeJournal) -> TestResult<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            step_budget_per_tick: 16,
            ..ShardConfig::default()
        },
        journal,
    )?)
}

type Row = (String, Vec<u8>, Vec<u8>);

#[track_caller]
fn compare<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> TestResult {
    if actual != expected {
        return Err(format!(
            "{}: expected {expected:?}, got {actual:?}",
            std::panic::Location::caller()
        )
        .into());
    }
    Ok(())
}

fn rows(path: &Path) -> TestResult<Vec<Row>> {
    let database = fjall::Database::builder(path).open()?;
    let mut rows = Vec::new();
    for name in FjallJournal::declared_keyspaces() {
        let keyspace = database.keyspace(name, fjall::KeyspaceCreateOptions::default)?;
        for entry in keyspace.iter() {
            let (key, value) = entry.into_inner()?;
            rows.push((name.to_owned(), key.to_vec(), value.to_vec()));
        }
    }
    Ok(rows)
}

#[test]
fn durable_completion_and_interrupted_resume_recover_without_reissuing_action() -> TestResult {
    crash_prefix(true)
}

#[test]
fn durable_completion_before_continuation_recovers_without_reissuing_action() -> TestResult {
    crash_prefix(false)
}

#[derive(Clone, Copy, Debug)]
struct Case {
    input: u32,
    output: i64,
    taint: Taint,
    copy_result: bool,
}

fn dispatch(
    journal: &FjallJournal,
    port: SharedRuntimeJournal,
    case: Case,
) -> TestResult<(Runtime, vb_core::ActionTicket, vb_core::ActionOutputReady)> {
    let mut source = SOURCE.replace("INPUT", &case.input.to_string());
    source.push_str(if case.copy_result { COPY } else { DIRECT });
    let workflow = vb_compile::compile_workflow(source.as_bytes())?;
    let action = workflow
        .to_parts()
        .nodes
        .iter()
        .find_map(|node| {
            matches!(node.kind, vb_core::CompiledNodeKind::Do { .. }).then_some(node.id)
        })
        .ok_or("compiled action absent")?;
    let output = workflow
        .node(action)
        .and_then(|node| node.output.slot())
        .ok_or("action output absent")?;
    let contract = vb_core::ActionContract {
        id: vb_core::ActionId::new(0),
        name: vb_core::action::ActionName::new("strict-resume-prefix")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 64,
        max_output_bytes: 64,
        timeout_ms: 1_000,
        idempotency: vb_core::Idempotency::DeterministicPure,
        side_effect: vb_core::SideEffect::None,
        retry_safety: vb_core::RetrySafety::Safe,
        required_capabilities: Box::new([]),
    };
    vb_storage::submit_artifact_with_contracts(
        journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
    )?;
    let mut live = runtime(port)?;
    live.submit_direct_with_grants_and_contracts(
        RUN,
        workflow,
        CapabilitySet::empty(),
        Box::from([contract]),
    )?;
    for _ in 0..12 {
        live.tick_all()?;
        if live
            .lookup_pending_action_ticket(RUN, u64::from(action.get()))
            .is_some()
        {
            break;
        }
    }
    let ticket = live
        .lookup_pending_action_ticket(RUN, u64::from(action.get()))
        .ok_or("issued ticket absent")?;
    let input = journal
        .events_for_run_full(RUN)?
        .into_iter()
        .find_map(|event| match event {
            JournalEvent::ActionScheduledTicket {
                ticket: issued,
                input,
                ..
            } if issued == ticket => Some(input),
            _ => None,
        })
        .ok_or("no durable schedule for issued ticket")?;
    compare(
        live.inspect_run_state(RUN)?.frame.read_slot(input)?,
        &SlotValue::I64(i64::from(case.input)),
    )?;
    let value = SlotValue::I64(case.output);
    let ready = vb_core::ActionOutputReady {
        output_slot: output,
        value,
        taint: case.taint,
        encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
    };
    live.complete_action_with_output(ticket, ready)?;
    Ok((live, ticket, ready))
}

/// A process that stopped right after its completed action and its resume became durable.
fn crashed_after_resume(path: &Path) -> TestResult<(Arc<FjallJournal>, Runtime)> {
    let case = Case {
        input: 42,
        output: 73,
        taint: Taint::Random,
        copy_result: true,
    };
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let port = Arc::new(cut::CutJournal::new(journal.clone()));
    let (mut live, _ticket, _ready) = dispatch(&journal, port, case)?;
    assert_poisoned_tick(&mut live);
    live.resume_run(RUN)?;
    assert_poisoned_tick(&mut live);
    Ok((journal, live))
}

fn crash_prefix(interrupted: bool) -> TestResult {
    recover(
        Case {
            input: 42,
            output: 73,
            taint: Taint::Clean,
            copy_result: false,
        },
        interrupted,
    )?;
    Ok(())
}

fn assert_poisoned_tick(live: &mut Runtime) {
    assert_eq!(live.tick_all(), Err(RuntimeError::JournalPoisoned));
}

fn assert_completed_output(
    value: &SlotValue,
    taint: Taint,
    pending: Option<vb_core::ActionTicket>,
    ready: &vb_core::ActionOutputReady,
) {
    assert_eq!(value, &ready.value);
    assert_eq!(taint, ready.taint);
    assert_eq!(pending, None);
}

fn assert_completion_prefix(
    prefix: &[JournalEvent],
    interrupted: bool,
    ticket: vb_core::ActionTicket,
) {
    let resumes = prefix
        .iter()
        .filter(|event| matches!(event, JournalEvent::RunResumed { .. }));
    assert_eq!(resumes.count(), usize::from(interrupted));
    let completed = prefix.iter().filter(|event| {
        matches!(event, JournalEvent::ActionCompletedEnvelope { ticket: actual, .. } if *actual == ticket)
    });
    assert_eq!(completed.count(), 1);
}

fn recover(case: Case, interrupted: bool) -> TestResult<Vec<JournalEvent>> {
    let directory = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    let port = Arc::new(cut::CutJournal::new(journal.clone()));
    let (mut live, ticket, ready) = dispatch(&journal, port, case)?;
    let output = ready.output_slot;
    assert_poisoned_tick(&mut live);
    let mut state = live.inspect_run_state(RUN)?.clone();
    assert_completed_output(
        state.frame.read_slot(output)?,
        state.frame.read_taint(output)?,
        live.lookup_pending_action_ticket(RUN, u64::from(ticket.step.get())),
        &ready,
    );
    if interrupted {
        live.resume_run(RUN)?;
        assert_poisoned_tick(&mut live);
    }
    let prefix = journal.events_for_run_full(RUN)?;
    assert_completion_prefix(&prefix, interrupted, ticket);
    if interrupted {
        let resumed = prefix
            .iter()
            .find(|event| matches!(event, JournalEvent::RunResumed { .. }))
            .ok_or("durable resume absent")?;
        state.journal_bytes_written = state
            .journal_bytes_written
            .checked_add(u64::try_from(postcard::to_allocvec(resumed)?.len())?)
            .ok_or("journal accounting overflow")?;
    }
    compare(live.inspect_run_state(RUN)?, &state)?;
    let receipt = journal.run_inputs(RUN)?;
    drop(live);
    drop(journal);
    let before = rows(directory.path())?;

    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    let mut recovered = runtime(StorageRuntimeJournal::shared_strict(journal.clone()))?;
    let events = resume(&mut recovered, &journal, &prefix)?;
    compare(&journal.run_inputs(RUN)?, &receipt)?;
    drop(recovered);
    drop(journal);
    let terminal_rows = rows(directory.path())?;
    if terminal_rows == before {
        return Err("terminal transition left storage unchanged".into());
    }
    verify_terminal(directory.path(), ticket, ready, &events, receipt)?;
    compare(rows(directory.path())?, terminal_rows)?;
    Ok(events)
}

fn resume(
    recovered: &mut Runtime,
    journal: &FjallJournal,
    prefix: &[JournalEvent],
) -> TestResult<Vec<JournalEvent>> {
    let product = recovered.recover_product(RUN)?;
    if !matches!(
        product,
        vb_runtime::recovery::RuntimeRecoveryProduct::Resumable(_)
    ) {
        return Err(format!("unexpected recovery product {product:?}").into());
    }
    recovered.recover_and_resume(RUN)?;
    finish(recovered, journal, prefix)
}

fn finish(
    recovered: &mut Runtime,
    journal: &FjallJournal,
    prefix: &[JournalEvent],
) -> TestResult<Vec<JournalEvent>> {
    for _ in 0..12 {
        recovered.tick_all()?;
        if recovered.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    if recovered.counters_snapshot().runs_completed != 1 {
        return Err(format!(
            "expected one completion: state={:?} pending={:?} events={:?}",
            recovered.inspect_run_state(RUN),
            recovered.pending_boundary_snapshot(8),
            journal.events_for_run_full(RUN)?
        )
        .into());
    }
    let events = journal.events_for_run_full(RUN)?;
    assert_finished_journal(&events, prefix);
    Ok(events)
}

fn assert_finished_journal(events: &[JournalEvent], prefix: &[JournalEvent]) {
    assert_eq!(events.get(..prefix.len()), Some(prefix));
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::ActionScheduledTicket { .. }))
            .count(),
        1,
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::ActionCompletedEnvelope { .. }))
            .count(),
        1,
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunFinished { .. }))
            .count(),
        1,
    );
}

fn verify_terminal(
    path: &Path,
    ticket: vb_core::ActionTicket,
    ready: vb_core::ActionOutputReady,
    events: &[JournalEvent],
    receipt: Option<vb_storage::RunInputsRecord>,
) -> TestResult {
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let mut recovered = runtime(StorageRuntimeJournal::shared_strict(journal.clone()))?;
    let counters = recovered.counters_snapshot();
    let boundary = recovered.pending_boundary_snapshot(8);
    assert_terminal_resume_refused(&recovered);
    assert_eq!(
        recovered.complete_action_with_output(ticket, ready),
        Err(RuntimeError::RunNotFound)
    );
    assert_late_completion_ignored(&mut recovered, counters, boundary);
    assert_terminal_records(
        &journal.events_for_run_full(RUN)?,
        events,
        journal.run_inputs(RUN)?,
        receipt,
    );
    Ok(())
}

fn assert_terminal_resume_refused(recovered: &Runtime) {
    assert_eq!(
        recovered.recover_and_resume(RUN),
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("terminal_state"),
        }),
    );
}

fn assert_late_completion_ignored(
    recovered: &mut Runtime,
    counters: vb_runtime::counters::CounterSnapshot,
    boundary: vb_runtime::runtime::RuntimePendingBoundarySnapshot,
) {
    assert_eq!(recovered.tick_all(), Ok(true));
    assert_eq!(recovered.counters_snapshot(), counters);
    assert_eq!(recovered.pending_boundary_snapshot(8), boundary);
}

fn assert_terminal_records(
    actual: &[JournalEvent],
    expected: &[JournalEvent],
    receipt: Option<vb_storage::RunInputsRecord>,
    expected_receipt: Option<vb_storage::RunInputsRecord>,
) {
    assert_eq!(actual, expected);
    assert_eq!(receipt, expected_receipt);
}

fn uninterrupted(case: Case) -> TestResult<Vec<JournalEvent>> {
    let directory = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    let port = StorageRuntimeJournal::shared_strict(journal.clone());
    let (mut live, _, _) = dispatch(&journal, port, case)?;
    for _ in 0..12 {
        live.tick_all()?;
        if live.counters_snapshot().runs_completed == 1 {
            return Ok(journal.events_for_run_full(RUN)?);
        }
    }
    Err("uninterrupted run exceeded tick budget".into())
}

#[derive(Debug, PartialEq, Eq)]
struct Observation {
    actions: Vec<JournalEvent>,
    result: vb_core::SlotIdx,
    slots: Vec<vb_storage::recovery::RecoveredSlotEntry>,
}

fn assert_terminal_result(
    run: RunId,
    attempt: u16,
    extra: Option<(RunId, vb_core::SlotIdx, u16)>,
    slot: &vb_storage::recovery::RecoveredSlotEntry,
    case: Case,
) {
    assert_eq!(extra, None);
    assert_eq!(run, RUN);
    assert_eq!(attempt, 1);
    assert_eq!(slot.value, SlotValue::I64(case.output));
    assert_eq!(slot.taint, case.taint);
}

fn observe(events: Vec<JournalEvent>, case: Case) -> TestResult<Observation> {
    let frame = vb_storage::recovery::recover_raw_runtime_frame_seed_from_events(&events)?;
    if !frame.pending_actions.is_empty() {
        return Err("pending actions after completion".into());
    }
    let mut finished = events.iter().filter_map(|event| match event {
        JournalEvent::RunFinished {
            run,
            result,
            attempt,
            ..
        } => Some((*run, *result, *attempt)),
        _ => None,
    });
    let (run, result, attempt) = finished.next().ok_or("missing result")?;
    let slot = frame
        .slots
        .iter()
        .find(|entry| entry.slot == result)
        .ok_or("result slot absent")?;
    assert_terminal_result(run, attempt, finished.next(), slot, case);
    // Resume records carry wall-clock timestamps and shift subsequent sequence numbers.
    // Both action records precede the cut, so compare their complete envelopes.
    let actions: Vec<_> = events
        .into_iter()
        .filter(|event| {
            matches!(
                event,
                JournalEvent::ActionScheduledTicket { .. }
                    | JournalEvent::ActionCompletedEnvelope { .. }
            )
        })
        .collect();
    if !matches!(actions.as_slice(), [
        JournalEvent::ActionScheduledTicket {ticket: a, ..},
        JournalEvent::ActionCompletedEnvelope {ticket: b, output, ..}
    ] if a == b && *output != result)
    {
        return Err(format!("expected one matching action pair: {actions:?}").into());
    }
    Ok(Observation {
        actions,
        result,
        slots: frame.slots,
    })
}

fn setting(name: &str, default: u64) -> TestResult<u64> {
    match std::env::var(name) {
        Ok(value) => Ok(value.parse()?),
        Err(std::env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(error.into()),
    }
}

// ResumeStateMachine.tla distinguishes refusing the Resumed append from
// failing to drive after it. Only the latter consumes a journal sequence.
fn check_refusal(
    live: &mut Runtime,
    journal: &FjallJournal,
    port: &cut::CutJournal,
    refusal: cut::Refusal,
    ticket: vb_core::ActionTicket,
) -> TestResult {
    let mut state = live.inspect_run_state(RUN)?.clone();
    let prefix = journal.events_for_run_full(RUN)?;
    let receipt = journal.run_inputs(RUN)?;
    port.arm(refusal)?;
    live.resume_run(RUN)?;
    assert_poisoned_tick(live);
    compare(port.consumed()?, true)?;
    let after = journal.events_for_run_full(RUN)?;
    compare(after.get(..prefix.len()), Some(prefix.as_slice()))?;
    match (refusal, after.get(prefix.len()..)) {
        (cut::Refusal::ResumeAppend, Some([])) => {}
        (cut::Refusal::FirstDriveWrite, Some([event @ JournalEvent::RunResumed { .. }])) => {
            check_next_resume(&prefix, event)?;
            state.journal_bytes_written = state
                .journal_bytes_written
                .checked_add(u64::try_from(postcard::to_allocvec(event)?.len())?)
                .ok_or("resume accounting overflow")?;
        }
        _ => return Err(format!("wrong journal suffix after {refusal:?}: {after:?}").into()),
    }
    compare(live.inspect_run_state(RUN)?, &state)?;
    compare(journal.run_inputs(RUN)?, receipt)?;
    compare(
        live.lookup_pending_action_ticket(RUN, u64::from(ticket.step.get())),
        None,
    )
}

fn check_next_resume(prefix: &[JournalEvent], event: &JournalEvent) -> TestResult {
    if !matches!(event, JournalEvent::RunResumed { run, .. } if *run == RUN) {
        return Err(format!("progress before resume: {event:?}").into());
    }
    let last = prefix.last().ok_or("missing durable completion")?;
    compare(last.seq().get().checked_add(1), Some(event.seq().get()))
}

// A reply racing a failed resume must never replace the durable completion,
// enqueue work, or advance the journal, even if the retry changes the value.
fn reject_redelivery(
    live: &mut Runtime,
    journal: &FjallJournal,
    ticket: vb_core::ActionTicket,
    ready: vb_core::ActionOutputReady,
) -> TestResult {
    let before = live.inspect_run_state(RUN)?.clone();
    let boundary = live.pending_boundary_snapshot(8);
    let prefix = journal.events_for_run_full(RUN)?;
    let receipt = journal.run_inputs(RUN)?;
    let SlotValue::I64(original) = ready.value else {
        return Err("expected integer action output".into());
    };
    let value = SlotValue::I64(!original);
    let conflicting = vb_core::ActionOutputReady {
        value,
        encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
        taint: if ready.taint == Taint::Clean {
            Taint::Secret
        } else {
            Taint::Clean
        },
        ..ready
    };
    for reply in [ready, conflicting] {
        assert_eq!(
            live.complete_action_with_output(ticket, reply),
            Err(RuntimeError::InvalidActionCompletion)
        );
        compare(live.inspect_run_state(RUN)?, &before)?;
        compare(&live.pending_boundary_snapshot(8), &boundary)?;
        compare(&journal.events_for_run_full(RUN)?, &prefix)?;
        compare(&journal.run_inputs(RUN)?, &receipt)?;
    }
    Ok(())
}

fn scripted_retry(case: Case, faults: &[cut::Refusal], reopen: bool) -> TestResult<Observation> {
    let directory = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    let port = Arc::new(cut::CutJournal::new(journal.clone()));
    let (mut live, ticket, ready) = dispatch(&journal, port.clone(), case)?;
    assert_poisoned_tick(&mut live);
    let receipt = journal.run_inputs(RUN)?;
    for &fault in faults {
        check_refusal(&mut live, &journal, &port, fault, ticket)?;
        reject_redelivery(&mut live, &journal, ticket, ready)?;
    }
    let prefix = journal.events_for_run_full(RUN)?;
    drop(port);
    let events = if reopen {
        drop(live);
        drop(journal);
        // Reject the first write on three independent boots, then recover cleanly.
        for _ in 0..3 {
            let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
            let port = Arc::new(cut::CutJournal::refuse_first_write(journal.clone()));
            let mut recovering = runtime(port.clone())?;
            recovering.recover_and_resume(RUN)?;
            assert_poisoned_tick(&mut recovering);
            compare(port.consumed()?, true)?;
            compare(&journal.events_for_run_full(RUN)?, &prefix)?;
            compare(&journal.run_inputs(RUN)?, &receipt)?;
            compare(
                recovering.lookup_pending_action_ticket(RUN, u64::from(ticket.step.get())),
                None,
            )?;
            compare(recovering.counters_snapshot().runs_completed, 0)?;
        }
        let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
        let mut recovered = runtime(StorageRuntimeJournal::shared_strict(journal.clone()))?;
        let events = resume(&mut recovered, &journal, &prefix)?;
        compare(&journal.run_inputs(RUN)?, &receipt)?;
        events
    } else {
        live.resume_run(RUN)?;
        let events = finish(&mut live, &journal, &prefix)?;
        let suffix = events
            .get(prefix.len()..)
            .ok_or("truncated retry journal")?;
        check_next_resume(&prefix, suffix.first().ok_or("no progress on retry")?)?;
        compare(
            suffix
                .iter()
                .filter(|event| matches!(event, JournalEvent::RunResumed { .. }))
                .count(),
            1,
        )?;
        drop(live);
        drop(journal);
        events
    };
    verify_terminal(directory.path(), ticket, ready, &events, receipt)?;
    observe(events, case)
}

#[test]
fn scripted_resume_refusals_preserve_retry_authority() -> TestResult {
    use cut::Refusal::{FirstDriveWrite, ResumeAppend};
    let case = Case {
        input: 42,
        output: -73,
        taint: Taint::Secret,
        copy_result: true,
    };
    let expected = observe(uninterrupted(case)?, case)?;
    for faults in [
        [ResumeAppend, ResumeAppend],
        [ResumeAppend, FirstDriveWrite],
        [FirstDriveWrite, ResumeAppend],
        [FirstDriveWrite, FirstDriveWrite],
    ] {
        for reopen in [false, true] {
            eprintln!("resume refusals={faults:?} reopen={reopen}");
            compare(&scripted_retry(case, &faults, reopen)?, &expected)?;
        }
    }
    Ok(())
}

#[test]
fn seeded_strict_workflow_replay_matches_uninterrupted() -> TestResult {
    let first = setting("VB_DST_SEED", 0)?;
    let cases = setting("VB_DST_WORKFLOW_CASES", 8)?;
    if !(1..=4096).contains(&cases) {
        return Err("VB_DST_WORKFLOW_CASES must be in 1..=4096".into());
    }
    for offset in 0..cases {
        let seed = first.wrapping_add(offset);
        let case = Case {
            input: u32::try_from(seed & 0xffff)?,
            copy_result: true,
            output: i64::from_le_bytes(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15).to_le_bytes()),
            taint: if seed & 2 == 0 {
                Taint::Clean
            } else {
                Taint::Secret
            },
        };
        eprintln!("Replay with VB_DST_SEED={seed} VB_DST_WORKFLOW_CASES=1 {case:?}");
        let expected = observe(uninterrupted(case)?, case)?;
        let actual = observe(recover(case, seed & 1 != 0)?, case)?;
        compare(&actual, &expected)?;
        // Every aligned 64-seed window crosses all 16 four-refusal histories
        // with both taints and both live retry and cold reopen.
        let faults: [cut::Refusal; 4] = std::array::from_fn(|index| {
            if seed & (4 << index) == 0 {
                cut::Refusal::ResumeAppend
            } else {
                cut::Refusal::FirstDriveWrite
            }
        });
        let reopen = seed & 1 != 0;
        eprintln!("resume refusals={faults:?} reopen={reopen}");
        compare(scripted_retry(case, &faults, reopen)?, expected)?;
    }
    Ok(())
}
