#![forbid(unsafe_code)]

use std::num::NonZeroUsize;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use vb_core::{
    ActionContract, ActionOutputReady, ActionTicket, CapabilitySet, CompiledNodeKind, RunId,
    RuntimePolicy, SlotIdx, SlotValue, Taint,
};
use vb_runtime::journal::{
    RuntimeJournal, RuntimeJournalEvent, SharedRuntimeJournal, StorageRuntimeJournal,
};
use vb_runtime::{RuntimeResult, runtime::Runtime, shard::ShardConfig};
use vb_storage::recovery::{
    ActionReplayTracker, RunSnapshot, load_snapshot, recover_full_journal,
    recover_snapshot_plus_tail,
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(7841);
const CRASH_EXIT: i32 = 86;
const CHILD_DB: &str = "VB_LAB_CHILD_DATABASE";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    Dispatch,
    Scheduled,
    Completed,
}

#[test]
fn minimal_action_dispatch() -> TestResult {
    exercise("minimal_action_dispatch", Cut::Dispatch)
}

#[test]
fn issue_triage_action_scheduled() -> TestResult {
    exercise("issue_triage_action_scheduled", Cut::Scheduled)
}

#[test]
fn issue_triage_action_completed_before_slot_write() -> TestResult {
    exercise(
        "issue_triage_action_completed_before_slot_write",
        Cut::Completed,
    )
}

fn exercise(test: &str, cut: Cut) -> TestResult {
    if let Some(path) = std::env::var_os(CHILD_DB) {
        return execute_until_cut(Path::new(&path), cut);
    }
    let db = tempfile::tempdir()?;
    let status = Command::new(std::env::current_exe()?)
        .args(["--exact", test, "--nocapture"])
        .env(CHILD_DB, db.path())
        .status()?;
    assert_eq!(
        status.code(),
        Some(CRASH_EXIT),
        "child missed the append cut"
    );
    let journal = Arc::new(FjallJournal::open(db.path(), None)?);
    let prefix = journal.events_for_run_full(RUN)?;
    let (ticket, output) = prefix
        .iter()
        .find_map(|event| match event {
            JournalEvent::ActionScheduledTicket { ticket, output, .. } => Some((*ticket, *output)),
            _ => None,
        })
        .ok_or("no durable dispatch")?;
    let completed = cut == Cut::Completed;
    assert_eq!(
        prefix
            .iter()
            .filter(|event| matches!(event, JournalEvent::ActionCompletedEnvelope { .. }))
            .count(),
        usize::from(completed)
    );
    let mut live = runtime(StorageRuntimeJournal::shared_strict(journal.clone()))?;
    live.recover_and_resume(RUN)?;
    live.tick_all()?;
    let pending = live.lookup_pending_action_ticket(RUN, u64::from(ticket.step.get()));
    if completed {
        assert_eq!(pending, None, "durable output must not dispatch again");
    } else {
        assert_eq!(
            pending,
            Some(ticket),
            "recovery must preserve action authority"
        );
        live.complete_action_with_output(ticket, outcome(output)?)?;
    }
    for _ in 0..12 {
        live.tick_all()?;
        if live.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    assert_eq!(live.counters_snapshot().runs_completed, 1);
    let events = journal.events_for_run_full(RUN)?;
    assert_eq!(events.get(..prefix.len()), Some(prefix.as_slice()));
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, JournalEvent::ActionScheduledTicket { .. }))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, JournalEvent::ActionCompletedEnvelope { .. }))
            .count(),
        1
    );
    let value = events
        .iter()
        .find_map(|event| match event {
            JournalEvent::ActionCompletedEnvelope {
                ticket: actual,
                value,
                output: slot,
                taint: Taint::Clean,
                ..
            } if *actual == ticket && *slot == output => Some(value),
            _ => None,
        })
        .ok_or("completion did not preserve ticket, output slot and taint")?;
    assert_eq!(
        postcard::from_bytes::<SlotValue>(value)?,
        SlotValue::I64(73)
    );
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::RunFinished { .. }))
            .count(),
        1
    );
    drop(live);
    check_replay(&journal, ticket)
}

fn check_replay(journal: &FjallJournal, ticket: ActionTicket) -> TestResult {
    let mut full_tracker = ActionReplayTracker::new();
    let expected = action_contract()?;
    let digest = vb_core::WorkflowDigest::from_bytes(
        blake3::hash(&postcard::to_allocvec(&expected)?).into(),
    );
    let abi = [(expected.id, digest)];
    let full = recover_full_journal(journal, RUN, &mut full_tracker, &abi, &[])?;
    let Some((JournalEvent::RunAccepted { seq, workflow, .. }, after_admission)) =
        full.split_first()
    else {
        return Err("journal lacks admission".into());
    };
    // No slots exist at admission. All scheduling and completion must come from the tail.
    journal.put_snapshot(&RunSnapshot {
        run: RUN,
        seq: *seq,
        workflow: *workflow,
        slots: Vec::new(),
        taint: Vec::new(),
    })?;
    let snapshot = load_snapshot(journal, RUN, *seq)?;
    let mut tracker = ActionReplayTracker::new();
    let replay =
        recover_snapshot_plus_tail(&snapshot, &journal.events_for_run(RUN)?, &mut tracker, &abi)?;
    assert_eq!(replay, after_admission);
    assert!(full_tracker.has_completed(ticket.action, ticket.step));
    assert!(tracker.has_completed(ticket.action, ticket.step));
    assert!(!tracker.has_failed(ticket.action, ticket.step));
    Ok(())
}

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

fn outcome(output_slot: SlotIdx) -> TestResult<ActionOutputReady> {
    let value = SlotValue::I64(73);
    Ok(ActionOutputReady {
        output_slot,
        value,
        taint: Taint::Clean,
        encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
    })
}

fn action_contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: vb_core::ActionId::new(0),
        name: vb_core::action::ActionName::new("classify")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 64,
        max_output_bytes: 64,
        timeout_ms: 1000,
        idempotency: vb_core::Idempotency::DeterministicPure,
        side_effect: vb_core::SideEffect::None,
        retry_safety: vb_core::RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

fn execute_until_cut(path: &Path, cut: Cut) -> TestResult {
    let name = if cut == Cut::Dispatch {
        "minimal"
    } else {
        "issue_triage"
    };
    let source = format!(
        "version: velvet-ballistics/v1\nname: {name}\nwhen: {{manual: {{}}}}\nsteps:\n  - id: seed\n    set: {{output: seed, value: '42'}}\n  - id: classify\n    do: {{action: '0', input: '$seed'}}\n  - id: done\n    finish: {{result: '$step.classify'}}\n"
    );
    let workflow = vb_compile::compile_workflow(source.as_bytes())?;
    let step = workflow
        .to_parts()
        .nodes
        .iter()
        .find_map(|node| matches!(node.kind, CompiledNodeKind::Do { .. }).then_some(node.id))
        .ok_or("missing classify action")?;
    let output = workflow
        .node(step)
        .and_then(|node| node.output.slot())
        .ok_or("missing output")?;
    let contract = action_contract()?;
    let journal = Arc::new(FjallJournal::open(path, None)?);
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        std::slice::from_ref(&contract),
    )?;
    let mut live = runtime(Arc::new(CrashJournal {
        inner: StorageRuntimeJournal::strict(journal),
        cut,
    }))?;
    live.submit_direct_with_grants_and_contracts(
        RUN,
        workflow,
        CapabilitySet::empty(),
        Box::from([contract]),
    )?;
    for _ in 0..12 {
        live.tick_all()?;
        if let Some(ticket) = live.lookup_pending_action_ticket(RUN, u64::from(step.get())) {
            if cut == Cut::Dispatch {
                std::process::exit(CRASH_EXIT);
            }
            live.complete_action_with_output(ticket, outcome(output)?)?;
        }
    }
    Err("requested cut was never reached".into())
}

struct CrashJournal {
    inner: StorageRuntimeJournal,
    cut: Cut,
}

impl RuntimeJournal for CrashJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }
    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }
    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }
    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)
    }
    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }
    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }
    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.inner.append_sequenced_batch(events, seq)?;
        // Exit before handing the durable acknowledgement back to the shard. No Drop or clean close.
        if events.iter().any(|e| {
            matches!(
                (self.cut, e),
                (
                    Cut::Scheduled,
                    RuntimeJournalEvent::ActionScheduledTicket { .. }
                ) | (
                    Cut::Completed,
                    RuntimeJournalEvent::ActionCompletedEnvelope { .. }
                )
            )
        }) {
            std::process::exit(CRASH_EXIT);
        }
        Ok(())
    }
    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
}
