#![forbid(unsafe_code)]

//! Drives a two-action run through every history of the TLA+ module
//! RetryAttemptRecovery: operator retries and a crash between any two writes.

#[macro_use]
#[path = "../../vb_storage/src/test_assertions.rs"]
mod test_assertions;

use std::num::{NonZeroU16, NonZeroUsize};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetryPolicy, RetrySafety, SideEffect,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_runtime::RuntimeResult;
use vb_runtime::journal::{RuntimeJournal, RuntimeJournalEvent, StorageRuntimeJournal};
use vb_runtime::recovery::RuntimeRecoveryProduct;
use vb_runtime::run_checkpoint::RunCheckpointV1;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_storage::{EventSeq, FjallJournal, JournalEvent, RunInputsRecord};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(91_001);

/// Accepts a number of writes and refuses the rest, like a process that died.
struct WriteLimit {
    inner: StorageRuntimeJournal,
    left: Arc<AtomicUsize>,
}

impl WriteLimit {
    fn take(&self) -> RuntimeResult<()> {
        self.left
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .map(|_| ())
            .map_err(|_| vb_runtime::RuntimeError::JournalPoisoned)
    }
}

impl RuntimeJournal for WriteLimit {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.take()?;
        self.inner.append_sequenced(event, seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.take()?;
        self.inner.append_sequenced_batch(events, start_seq)
    }

    fn append_attempt_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        attempt: NonZeroU16,
    ) -> RuntimeResult<()> {
        self.take()?;
        self.inner.append_attempt_batch(events, start_seq, attempt)
    }

    /// The model starts after admission.
    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        start_seq: EventSeq,
        inputs: RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, start_seq, inputs)
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
}

struct Process {
    journal: Arc<FjallJournal>,
    runtime: Runtime,
    writes: Arc<AtomicUsize>,
}

impl Process {
    fn open(path: &Path) -> TestResult<Self> {
        let journal = Arc::new(FjallJournal::open(path, None)?);
        let writes = Arc::new(AtomicUsize::new(usize::MAX));
        let adapter = Arc::new(WriteLimit {
            inner: StorageRuntimeJournal::journaled(journal.clone()),
            left: writes.clone(),
        });
        let runtime = Runtime::new(NonZeroUsize::MIN, ShardConfig::default(), adapter)?;
        Ok(Self {
            journal,
            runtime,
            writes,
        })
    }

    fn submit(&mut self) -> TestResult {
        let workflow = two_actions()?;
        let contracts: Box<[ActionContract]> = Box::from([action_contract()?]);
        vb_storage::submit_artifact_with_contracts(
            &self.journal,
            &workflow,
            RuntimePolicy::Strict,
            &contracts,
        )?;
        self.runtime
            .submit_direct_with_inputs_grants_and_contracts(
                RUN,
                workflow,
                Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
                CapabilitySet::empty(),
                contracts,
            )?;
        Ok(())
    }

    fn events(&self) -> TestResult<Vec<JournalEvent>> {
        Ok(self.journal.events_for_run_full(RUN)?)
    }

    fn pending(&self) -> Option<ActionTicket> {
        (0..2).find_map(|step| self.runtime.lookup_pending_action_ticket(RUN, step))
    }

    fn retry(&self) -> TestResult {
        let events = self.events()?;
        let Some(JournalEvent::RetryCheckpoint { payload, seq, .. }) = events.last() else {
            return Err("no retry checkpoint at the journal head".into());
        };
        let checkpoint: RunCheckpointV1 = postcard::from_bytes(payload)?;
        let next = seq.get().checked_add(1).ok_or("sequence overflow")?;
        Ok(self
            .runtime
            .recover_retry(RUN, checkpoint, EventSeq::new(next))?)
    }

    fn snapshot(&self) -> TestResult<String> {
        let state = self.runtime.inspect_run_state(RUN)?;
        Ok(format!(
            "attempt {} frame {:?} store {:?} tries {:?} bytes {} ticket {:?}",
            state.run_attempt,
            state.frame.checkpoint_v1(),
            state.store.checkpoint_v1(),
            state.action_attempts,
            state.journal_bytes_written,
            self.pending()
        ))
    }
}

fn two_actions() -> TestResult<CompiledWorkflow> {
    let action = |step: u16, next: u16| {
        node(
            StepIdx::new(step),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: SlotIdx::new(step),
            },
            Some(SlotIdx::new(next)),
            Some(StepIdx::new(next)),
        )
    };
    let finish = CompiledNodeKind::Finish {
        result: SlotIdx::new(2),
    };
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("retry-attempt-resume"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([
            action(0, 1),
            action(1, 2),
            node(StepIdx::new(2), finish, None, None),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let bytes = postcard::to_allocvec(&parts)?;
    parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&bytes).as_bytes());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn action_contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

/// The writes of a history in the letters of the model.
fn step_number(step: StepIdx) -> u32 {
    u32::from(step.get()).saturating_add(1)
}

fn letters(events: &[JournalEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::ActionScheduledTicket { ticket, .. } => Some(format!(
                "D{}@{}",
                step_number(ticket.step),
                ticket.run_attempt
            )),
            JournalEvent::ActionCompletedEnvelope { .. } => Some("C".into()),
            JournalEvent::RunFailedEvent { .. } => Some("F".into()),
            JournalEvent::RetryCheckpoint { .. } => Some("K".into()),
            _ => None,
        })
        .collect()
}

fn is_write(letter: &str) -> bool {
    letter.starts_with(['D', 'C', 'F', 'K'])
}

/// Writes this process commits before it dies, or no limit if it lives on.
fn writes_before_crash(rest: &[&str]) -> usize {
    let mut writes = 0_usize;
    for &letter in rest {
        match letter {
            "X" => return writes,
            "R" => break,
            // A failure and its checkpoint are one write.
            "K" => (),
            _ if is_write(letter) => writes = writes.saturating_add(1),
            _ => (),
        }
    }
    usize::MAX
}

struct Replayed {
    directory: tempfile::TempDir,
    process: Option<Process>,
    live: String,
}

impl Replayed {
    fn process(&mut self) -> TestResult<&mut Process> {
        self.process.as_mut().ok_or_else(|| "no process".into())
    }

    fn reopen(&mut self) -> TestResult<&mut Process> {
        self.process = None;
        self.process = Some(Process::open(self.directory.path())?);
        self.process()
    }

    /// Runs until the engine waits. Only a process that is due to die may fail.
    fn tick(&mut self, limited: bool) -> TestResult {
        match self.process()?.runtime.tick_all() {
            Err(error) if !limited => Err(error.into()),
            _ => Ok(()),
        }
    }

    fn apply(&mut self, path: &[&str], index: usize) -> TestResult {
        let rest = path.get(index..).ok_or("index")?;
        let letter = *path.get(index).ok_or("index")?;
        let limited = writes_before_crash(rest) != usize::MAX;
        match letter {
            "C" | "F" => {
                self.settle(letter == "C")?;
                self.tick(limited)
            }
            // The engine writes these by itself.
            "K" => Ok(()),
            "X" => self.crash(path.get(..index).ok_or("index")?),
            "R" => {
                let after = rest.get(1..).ok_or("index")?;
                let process = self.reopen()?;
                refuse_terminal(process)?;
                process.retry()?;
                process
                    .writes
                    .store(writes_before_crash(after), Ordering::SeqCst);
                if after.first() == Some(&"X") {
                    return Ok(());
                }
                self.tick(writes_before_crash(after) != usize::MAX)
            }
            _ if letter.starts_with('V') => {
                self.recover(letter, path.get(..index).ok_or("index")?.contains(&"R"))
            }
            _ => self.dispatched(letter),
        }
    }

    fn settle(&mut self, complete: bool) -> TestResult {
        let process = self.process()?;
        let ticket = process.pending().ok_or("no pending action")?;
        if complete {
            let value = SlotValue::I64(42);
            let encoded_len = u32::try_from(postcard::to_allocvec(&value)?.len())?;
            let output = ActionOutputReady {
                output_slot: SlotIdx::new(
                    ticket
                        .step
                        .get()
                        .checked_add(1)
                        .ok_or("output slot overflow")?,
                ),
                value,
                taint: Taint::Clean,
                encoded_len,
            };
            Ok(process
                .runtime
                .complete_action_with_output(ticket, output)?)
        } else {
            let failure = ActionFailure {
                code: ActionFailureCode::Rejected,
                retry_policy: RetryPolicy::NonRetryable,
                taint: Taint::Clean,
                detail: None,
                encoded_len: 0,
            };
            Ok(process.runtime.fail_action(ticket, failure)?)
        }
    }

    fn dispatched(&mut self, letter: &str) -> TestResult {
        let process = self.process()?;
        let ticket = process.pending().ok_or("nothing was dispatched")?;
        let state = process.runtime.inspect_run_state(RUN)?;
        let found = format!("D{}@{}", step_number(state.frame.pc()), state.run_attempt);
        if found != letter || ticket.run_attempt != state.run_attempt.get() {
            return Err(format!("dispatched {found}, expected {letter}").into());
        }
        self.live = self.process()?.snapshot()?;
        Ok(())
    }

    fn crash(&mut self, done: &[&str]) -> TestResult {
        let events = self.reopen()?.events()?;
        let expected: Vec<_> = done.iter().filter(|l| is_write(l)).collect();
        if letters(&events).iter().ne(expected.iter().copied()) {
            return Err(format!("the disk holds {:?}", letters(&events)).into());
        }
        Ok(())
    }

    /// `V2@3+` recovers step 2 of attempt 3 with its action pending.
    fn recover(&mut self, letter: &str, retried: bool) -> TestResult {
        let live = self.live.clone();
        let process = self.process()?;
        let full = process.runtime.recover_product(RUN)?;
        if retried {
            retry_image::compare(process, &full)?;
        }
        let RuntimeRecoveryProduct::Resumable(product) = full else {
            return Err("the run is not resumable".into());
        };
        let pending = product.pending_action_ticket();
        process.runtime.recover_and_resume(RUN)?;
        process.runtime.tick_all()?;
        let state = process.runtime.inspect_run_state(RUN)?;
        let sign = if pending.is_some() { '+' } else { '-' };
        let found = format!(
            "V{}@{}{sign}",
            step_number(state.frame.pc()),
            state.run_attempt
        );
        if found != letter {
            return Err(format!("recovered {found}, expected {letter}").into());
        }
        let recovered = process.snapshot()?;
        if pending.is_some() && recovered != live {
            return Err(format!("recovered {recovered}\nlive      {live}").into());
        }
        Ok(())
    }

    fn finish(&mut self, path: &[&str], phase: &str) -> TestResult {
        let process = self.reopen()?;
        refuse_terminal(process)?;
        let events = process.events()?;
        let found = match events.last() {
            Some(JournalEvent::RunFinished { .. }) => "Finished",
            Some(JournalEvent::RunFailedEvent { .. }) => "Failed",
            Some(JournalEvent::RetryCheckpoint { .. }) => "Granted",
            _ => "Open",
        };
        let expected: Vec<_> = path.iter().filter(|l| is_write(l)).collect();
        if found != phase || letters(&events).iter().ne(expected.iter().copied()) {
            return Err(format!("ended {found} with {:?}", letters(&events)).into());
        }
        Ok(())
    }
}

/// A run that ended resumes only through an operator, never by itself.
fn refuse_terminal(process: &Process) -> TestResult {
    match process.runtime.recover_and_resume(RUN) {
        Err(vb_runtime::RuntimeError::RecoveryCannotResume { reason })
            if reason == "terminal_state" =>
        {
            Ok(())
        }
        other => Err(format!("an ended run was not refused as terminal: {other:?}").into()),
    }
}

fn replay(row: &str) -> TestResult {
    let (trace, phase) = row.split_once('|').ok_or("malformed row")?;
    let path: Vec<_> = trace.split_whitespace().collect();
    let mut replayed = Replayed {
        directory: tempfile::tempdir()?,
        process: None,
        live: String::new(),
    };
    let process = replayed.reopen()?;
    process.submit()?;
    process
        .writes
        .store(writes_before_crash(&path), Ordering::SeqCst);
    replayed.tick(writes_before_crash(&path) != usize::MAX)?;
    for (index, number) in (1..=path.len()).enumerate() {
        replayed
            .apply(&path, index)
            .map_err(|error| format!("letter {number}: {error}"))?;
    }
    replayed.finish(&path, phase)
}

#[test]
fn every_modelled_history_recovers_the_state_the_live_run_held() -> TestResult {
    let fixture = include_str!("fixtures/retry_attempt_recovery.txt");
    let failures: Vec<_> = fixture
        .lines()
        .filter_map(|row| replay(row).err().map(|error| format!("{row}: {error}")))
        .collect();
    if fixture.lines().count() != 70 || !failures.is_empty() {
        return Err(failures.join("\n").into());
    }
    Ok(())
}

#[path = "durable_retry_attempt_resume/mixed_ticket.rs"]
mod mixed_ticket;

#[path = "durable_retry_attempt_resume/retry_image.rs"]
mod retry_image;
