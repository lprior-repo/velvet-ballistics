//! A server on a journal of its own, and the next server on the rows it left.

use super::plans::Plan;
use super::{RUN, TestResult, now_ms};
use std::num::{NonZeroU16, NonZeroUsize};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionOutputReady, ActionTicket, RetryPolicy,
};
use vb_core::manual_gate as gate;
use vb_core::{ActionId, CapabilitySet, RuntimePolicy, SlotIdx, SlotValue, StepIdx, Taint};
use vb_runtime::journal::{RuntimeJournal, RuntimeJournalEvent, StorageRuntimeJournal};
use vb_runtime::run_checkpoint::RunCheckpointV1;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{AskAnswer, PendingTimerKind, ShardConfig};
use vb_runtime::{RuntimeError, RuntimeResult};
use vb_storage::recovery::complete_scalar::keeps_position;
use vb_storage::{EventSeq, FjallJournal, JournalEvent as E, RunInputsRecord};

/// Takes a number of batches and refuses the rest.
struct Port {
    inner: StorageRuntimeJournal,
    room: Arc<AtomicUsize>,
}

impl Port {
    fn take(&self) -> RuntimeResult<()> {
        let less = |room: usize| {
            if room == usize::MAX {
                Some(room)
            } else {
                room.checked_sub(1)
            }
        };
        self.room
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, less)
            .map(|_| ())
            .map_err(|_| RuntimeError::JournalFull { capacity: 0 })
    }
}

impl RuntimeJournal for Port {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn batch_room(&self) -> RuntimeResult<Option<usize>> {
        self.inner.batch_room()
    }

    fn batch_capacity(&self) -> Option<usize> {
        self.inner.batch_capacity()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.take()?;
        self.inner.append(event)
    }

    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<E> {
        self.inner.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.take()?;
        self.inner.append_sequenced_batch(events, seq)
    }

    fn append_attempt_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        attempt: NonZeroU16,
    ) -> RuntimeResult<()> {
        self.take()?;
        self.inner.append_attempt_batch(events, seq, attempt)
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
        inputs: RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)
    }

    fn append_gate_opened_bound_strict(
        &self,
        opened: gate::BoundManualGate,
        at_ms: u64,
        requester: gate::ApproverId,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.inner
            .append_gate_opened_bound_strict(opened, at_ms, requester, seq)
    }

    fn append_gate_decision_bound_strict(
        &self,
        record: gate::BoundGateOutcomeRecord,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.inner.append_gate_decision_bound_strict(record, seq)
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
}

pub(super) struct Server {
    plan: Arc<Plan>,
    pub(super) runtime: Runtime,
    db: Arc<FjallJournal>,
    room: Arc<AtomicUsize>,
    _dir: tempfile::TempDir,
}

/// Power losses are cuts between batches here. Nothing looks at an fsync, so the
/// journals may stand in memory.
fn directory() -> TestResult<tempfile::TempDir> {
    let memory = std::path::Path::new("/dev/shm");
    Ok(match tempfile::tempdir_in(memory) {
        Ok(dir) => dir,
        Err(_) => tempfile::tempdir()?,
    })
}

fn person(name: &str) -> TestResult<gate::ApproverId> {
    Ok(gate::ApproverId::new(name.to_owned()).ok_or("person")?)
}

fn role() -> TestResult<gate::ApproverRole> {
    Ok(gate::ApproverRole::new("release".to_owned()).ok_or("role")?)
}

fn digest(byte: u8) -> gate::GateDigest {
    gate::GateDigest::from_bytes([byte; 32])
}

impl Server {
    fn store(plan: &Plan) -> TestResult<(tempfile::TempDir, FjallJournal)> {
        let dir = directory()?;
        let db = FjallJournal::open(dir.path(), None)?;
        match &plan.submission {
            Some(submission) => {
                db.commit_run_submission(submission, RuntimePolicy::Strict)?;
            }
            None => {
                let _artifact = vb_storage::submit_artifact_with_contracts(
                    &db,
                    &plan.workflow,
                    RuntimePolicy::Strict,
                    &plan.contracts,
                )?;
            }
        }
        Ok((dir, db))
    }

    fn open(plan: &Arc<Plan>, dir: tempfile::TempDir) -> TestResult<Self> {
        let db = Arc::new(FjallJournal::open(dir.path(), None)?);
        let room = Arc::new(AtomicUsize::new(usize::MAX));
        let config = ShardConfig {
            policy: RuntimePolicy::Strict,
            step_budget_per_tick: plan.steps_per_tick,
            ..ShardConfig::default()
        };
        let port = Port {
            inner: StorageRuntimeJournal::strict(db.clone()),
            room: room.clone(),
        };
        let runtime = Runtime::new(NonZeroUsize::MIN, config, Arc::new(port))?;
        Ok(Self {
            plan: plan.clone(),
            runtime,
            db,
            room,
            _dir: dir,
        })
    }

    /// Admits a run and dies before its first step is written.
    pub(super) fn admits(plan: &Arc<Plan>) -> TestResult<Self> {
        let mut server = Self::start(plan)?;
        server.room.store(0, Ordering::SeqCst);
        match server.runtime.tick_all() {
            Err(RuntimeError::JournalFull { .. }) => Ok(server),
            other => Err(format!("the first step was not refused: {other:?}").into()),
        }
    }

    /// A server with a run in its queue. The first tick admits and drives it.
    pub(super) fn start(plan: &Arc<Plan>) -> TestResult<Self> {
        let (dir, db) = Self::store(plan)?;
        drop(db);
        let server = Self::open(plan, dir)?;
        if plan.submission.is_some() {
            server.runtime.activate_owned_submission(RUN, plan.source)?;
        } else {
            let inputs = plan.workflow.input_slots().iter();
            let inputs = inputs.map(|input| (input.slot, plan.input));
            server
                .runtime
                .submit_direct_with_tenant_inputs_grants_and_contracts(
                    RUN,
                    plan.workflow.clone(),
                    inputs.collect(),
                    CapabilitySet::empty(),
                    plan.contracts.clone(),
                    vb_core::ids::TenantId::new(7),
                )?;
        }
        Ok(server)
    }

    pub(super) fn rows(&self) -> TestResult<Vec<E>> {
        Ok(self.db.events_for_run_full(RUN)?)
    }

    /// A new server on a disk that holds what this one had committed. It read nothing yet.
    fn successor(&self, rows: &[E]) -> TestResult<Self> {
        let (dir, db) = Self::store(&self.plan)?;
        let kept = db.events_for_run_full(RUN)?.len();
        let left = rows.get(kept..).ok_or("the submission wrote more rows")?;
        let admission = left.iter().position(is_drive_row).unwrap_or(left.len());
        let (admission, driven) = left.split_at(admission);
        let strict = vb_storage::DurabilityProfile::Strict;
        if self.plan.submission.is_none() {
            let inputs = self.db.run_inputs(RUN)?.ok_or("run inputs")?;
            db.append_runtime_admission_batch(admission, &inputs, strict)?;
        } else if !admission.is_empty() {
            db.append_strict_batch(admission)?;
        }
        // A damaged history has a hole that the journal itself refuses.
        for row in driven {
            db.insert_event_unchecked(row)?;
        }
        db.persist_strict()?;
        drop(db);
        Self::open(&self.plan, dir)
    }

    /// The next server, and whether it took the run over.
    pub(super) fn dies(&self) -> TestResult<(Self, RuntimeResult<()>)> {
        self.leaves(&self.rows()?)
    }

    /// The next server on `rows`, which this one or an older one left.
    pub(super) fn leaves(&self, rows: &[E]) -> TestResult<(Self, RuntimeResult<()>)> {
        let mut next = self.successor(rows)?;
        let recovered = next.runtime.recover_stored_run(RUN);
        Ok((next, recovered))
    }

    /// Whether a server refuses the whole run when a row of the first drive is gone, or when a
    /// row of the admission stands behind the steps.
    pub(super) fn refuses_damage(&self, damage: &str) -> TestResult<bool> {
        let mut rows = self.rows()?;
        if damage == "lose" {
            let first = rows.iter().position(is_drive_row).ok_or("no step")?;
            let victim = first
                .checked_add(1)
                .filter(|index| *index < rows.len())
                .ok_or("no row after the first drive row")?;
            let _gone = rows.remove(victim);
        } else {
            let last = rows.last().ok_or("no rows")?.seq().get();
            rows.push(E::TenantAdmissionEvent {
                run: RUN,
                seq: EventSeq::new(last.checked_add(1).ok_or("late row sequence overflow")?),
                tenant: vb_core::ids::TenantId::new(7),
                cost_units: 1,
            });
        }
        let mut next = self.successor(&rows)?;
        let refused = next.runtime.recover_stored_run(RUN).is_err();
        Ok(refused && next.holds_nothing(None)?)
    }

    /// A refused run is not half in the engine and its journal is as it was.
    pub(super) fn holds_nothing(&self, before: Option<&[E]>) -> TestResult<bool> {
        let usage = self.runtime.usage_snapshot();
        Ok(self.runtime.inspect_run_state(RUN).is_err()
            && self.runtime.occupancy() == Default::default()
            && usage == Default::default()
            && self.runtime.capture_timer_entry(RUN).is_err()
            && before.is_none_or(|before| self.rows().is_ok_and(|rows| rows == before)))
    }

    pub(super) fn ticket(&self) -> Option<ActionTicket> {
        let ticket = |step: &StepIdx| {
            self.runtime
                .lookup_pending_action_ticket(RUN, u64::from(step.get()))
        };
        self.plan.mids.iter().find_map(|(step, _)| ticket(step))
    }

    /// What the model says about a run, read off the engine.
    pub(super) fn seen(&self) -> TestResult<String> {
        let rows = self.rows()?;
        let Ok(state) = self.runtime.inspect_run_state(RUN) else {
            return Ok(match rows.last() {
                Some(E::RunFinished { .. }) => "Finished",
                Some(E::RunFailedEvent { .. } | E::RetryCheckpoint { .. }) => "Failed",
                _ => "Aside",
            }
            .to_owned());
        };
        let timer = self.runtime.capture_timer_entry(RUN).ok();
        let acts = !self.plan.contracts.is_empty();
        let ask = self.runtime.current_pending_ask_ticket(RUN);
        let waiting = |step| state.frame.step_state(step) == Ok(vb_core::StepState::Waiting);
        let waits = self.plan.mids.iter().any(|(step, _)| waiting(*step));
        let phase = match (self.ticket(), timer.map(|timer| timer.kind), ask) {
            _ if self.runtime.occupancy().gates > 0 => "Gate".to_owned(),
            (Some(ticket), None, None) => format!("Ticket{}", ticket.attempt),
            (None, Some(PendingTimerKind::Wait), None) if acts => {
                // The step counts the try that the timer will start.
                let next = state.action_attempts.get(state.frame.pc().as_usize());
                format!(
                    "Timer{}",
                    next.ok_or("tries")?
                        .checked_sub(1)
                        .ok_or("zero timer attempt")?
                )
            }
            (None, Some(PendingTimerKind::Wait), None) => "Wait".to_owned(),
            (None, Some(PendingTimerKind::Ask), Some(_)) => {
                if self.plan.late { "Late" } else { "Ask" }.to_owned()
            }
            (None, None, Some(_)) => "Ask".to_owned(),
            (None, None, None) if waits => "Open".to_owned(),
            (None, None, None) => "None".to_owned(),
            other => return Err(format!("the run waits for {other:?}").into()),
        };
        let fence = rows.iter().rev().find_map(|row| match row {
            E::ActionScheduledTicket { ticket, .. } => Some(ticket.fencing_token),
            _ => None,
        });
        if let Some(ticket) = self.ticket()
            && Some(ticket.fencing_token) != fence
        {
            return Err(format!("{ticket:?} differs from its row").into());
        }
        // A value names the operation that made it, so the largest is the last.
        let result = |(_, slot): &(StepIdx, Option<SlotIdx>)| match state.frame.read_slot((*slot)?)
        {
            Ok(SlotValue::I64(value)) if acts || ask_answered(&rows) => Some(*value),
            _ => None,
        };
        let out = self.plan.mids.iter().filter_map(result).max().unwrap_or(0);
        let resumed = |row: &&E| matches!(row, E::RunResumed { .. });
        let resumes = rows.iter().filter(resumed).count();
        Ok(format!(
            "{phase}|{}|{}|{out}|{}|{}|{resumes}",
            state.frame.executed(),
            fence.unwrap_or(0),
            state.frame.parallel_in_flight(),
            state.run_attempt
        ))
    }

    /// Everything the engine holds for the run. A resume leaves a row, and with `bytes`
    /// false the rows are not counted.
    pub(super) fn whole(&self, bytes: bool) -> TestResult<String> {
        let Ok(state) = self.runtime.inspect_run_state(RUN) else {
            return self.seen();
        };
        let rows = self.rows()?;
        let ask = self.runtime.current_pending_ask_ticket(RUN);
        let timer = self.runtime.capture_timer_entry(RUN).ok();
        let counted = bytes.then(|| {
            (
                state.journal_bytes_written,
                ask,
                timer.map(|t| t.generation),
            )
        });
        // The last page empties the entry of its collect, and no row says so. The next step is
        // the one that finishes the collect, and it takes the entry away in both servers.
        let finishing = self
            .plan
            .workflow
            .node(state.frame.pc())
            .is_some_and(|node| {
                matches!(node.kind, vb_core::CompiledNodeKind::CollectFinish { .. })
            });
        let collect = if finishing {
            String::new()
        } else {
            format!("{:?}", state.collect_states)
        };
        Ok(format!(
            "{:?}\n{:?}\ntries {:?} attempt {} of {:?} from its own start {}\npages {}\n{:?} {:?} {:?}\ncounted {counted:?}\n{:?} {:?} {:?}",
            state.frame.checkpoint_v1(),
            state.store.checkpoint_v1(),
            state.action_attempts,
            state.run_attempt,
            state.admission,
            starts_as_written(state.run_started_millis, &rows),
            collect.split("start_millis").next().unwrap_or(&collect),
            self.ticket(),
            ask.map(|ask| (ask.ask_step(), ask.answer_slot())),
            timer.map(|timer| timer.kind),
            self.runtime.occupancy(),
            self.runtime.usage_snapshot(),
            self.runtime.shard_status(0)?,
        ))
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.runtime
            .capture_timer_entry(RUN)
            .ok()
            .map(|timer| timer.deadline)
    }

    fn settle(&mut self, value: i64) -> TestResult {
        let value = SlotValue::I64(value);
        let encoded_len = u32::try_from(postcard::to_allocvec(&value)?.len())?;
        let taint = Taint::DerivedFromSecret;
        if let Some(ticket) = self.ticket() {
            let node = self.plan.workflow.node(ticket.step).ok_or("node")?;
            let output_slot = node.output.slot().ok_or("output")?;
            let output = ActionOutputReady {
                output_slot,
                value,
                taint,
                encoded_len,
            };
            return Ok(self.runtime.complete_action_from_ipc(ticket, output)?);
        }
        let ask = self
            .runtime
            .current_pending_ask_ticket(RUN)
            .ok_or("no question")?;
        let answer = AskAnswer::new(ask, ask.answer_slot(), value, taint);
        Ok(self.runtime.answer_ask_from_ipc(answer)?)
    }

    fn fail(&self, for_good: bool) -> TestResult {
        let ticket = self.ticket().ok_or("no ticket")?;
        let failure = ActionFailure {
            retry_policy: if for_good {
                RetryPolicy::NonRetryable
            } else {
                RetryPolicy::Retryable
            },
            ..ActionFailureCode::Timeout.into()
        };
        Ok(self.runtime.fail_action_from_ipc(ticket, failure)?)
    }

    fn expire(&self) -> TestResult {
        let timer = self.runtime.capture_timer_entry(RUN)?;
        std::thread::sleep(timer.deadline.saturating_duration_since(Instant::now()));
        Ok(self.runtime.timer_entry_fired(timer)?)
    }

    fn open_gate(&self) -> TestResult {
        let state = self.runtime.inspect_run_state(RUN)?;
        let admission = state.admission.as_ref().ok_or("admission")?;
        let vb_storage::RunPolicyPin::Pinned(policy) = admission.policy_pin() else {
            return Err("policy".into());
        };
        let vb_storage::RunInputBinding::Digest(input) = admission.input_digest() else {
            return Err("input".into());
        };
        let bound =
            |digest: vb_core::WorkflowDigest| gate::GateDigest::from_bytes(digest.as_bytes());
        let opened = gate::BoundManualGate {
            gate: gate::ManualGate {
                id: gate::GateId::new(7),
                run: RUN,
                action: ActionId::new(9),
                risk: gate::RiskClass::High,
                compensatable: false,
                required_role: role()?,
                separation_of_duties: gate::SeparationOfDuties::DistinctFromRequester,
                evidence_bundle_digest: digest(1),
                prompt_digest: digest(2),
                timeout_ms: 3_600_000,
                escalation_policy_digest: digest(3),
                break_glass_allowed: true,
                approval_reason_required: true,
            },
            binding: gate::GateBinding {
                artifact_digest: bound(admission.artifact_digest()),
                policy_digest: bound(policy),
                input_digest: bound(input),
                attempt: state.run_attempt.get(),
            },
        };
        Ok(self
            .runtime
            .open_bound_gate(RUN, opened, now_ms()?, person("asks")?)?)
    }

    fn approve(&self) -> TestResult {
        let input = gate::GateDecisionInput {
            gate: gate::GateId::new(7),
            decision: gate::GateDecision::Approve,
            approver: person("approves")?,
            approver_role: role()?,
            requester: person("asks")?,
            reason: Some("seen".to_owned()),
            evidence_shown: true,
            evidence_bundle_digest: digest(1),
            delegated_to: None,
            break_glass_justification: None,
            decided_at_ms: now_ms()?,
        };
        Ok(self.runtime.submit_bound_gate_decision(RUN, input)?)
    }

    /// An operator starts the failed run again, on a new server.
    fn start_again(&mut self) -> TestResult {
        let next = self.successor(&self.rows()?)?;
        let rows = next.rows()?;
        let Some(E::RetryCheckpoint { payload, seq, .. }) = rows.last() else {
            return Err("the failed run left no checkpoint".into());
        };
        let checkpoint: RunCheckpointV1 = postcard::from_bytes(payload)?;
        let successor = seq.get().checked_add(1).ok_or("retry sequence overflow")?;
        next.runtime
            .recover_retry(RUN, checkpoint, EventSeq::new(successor))?;
        *self = next;
        Ok(())
    }

    /// Serves an operation and dies behind the first batch that it writes.
    pub(super) fn dies_behind_first_batch(
        &mut self,
        op: &str,
        ordinal: i64,
    ) -> TestResult<(Self, RuntimeResult<()>)> {
        self.tell(op, ordinal)?;
        self.room.store(1, Ordering::SeqCst);
        match self.runtime.tick_all() {
            Ok(_) | Err(RuntimeError::JournalFull { .. }) => self.dies(),
            Err(other) => Err(other.into()),
        }
    }

    /// One operation of the model and the tick that serves it.
    pub(super) fn apply(&mut self, op: &str, ordinal: i64) -> TestResult<&'static str> {
        let room = match op.chars().last() {
            Some('!') => 0,
            Some('/') => 1,
            _ => usize::MAX,
        };
        self.tell(op.trim_end_matches(['/', '!']), ordinal)?;
        self.room.store(room, Ordering::SeqCst);
        let served = self.runtime.tick_all();
        self.room.store(usize::MAX, Ordering::SeqCst);
        match served {
            Ok(_) if room == usize::MAX => Ok("Ok"),
            Err(RuntimeError::JournalFull { .. }) if room == 0 => Ok("Kept"),
            Err(RuntimeError::JournalFull { .. }) if room == 1 => Ok("Half"),
            other => Err(format!("unexpected tick {other:?}").into()),
        }
    }

    fn tell(&mut self, op: &str, ordinal: i64) -> TestResult {
        match op {
            "done" | "answer" => self.settle(ordinal)?,
            "fail" => self.fail(false)?,
            "give-up" => self.fail(true)?,
            "expire" => self.expire()?,
            "resume" | "poke" => self.runtime.resume_run(RUN)?,
            "retry" => self.start_again()?,
            "gate" => self.open_gate()?,
            "approve" => self.approve()?,
            "go" => {}
            other => return Err(format!("unknown operation {other}").into()),
        }
        Ok(())
    }
}

/// The lifetime of a run counts from the row of its admission.
fn starts_as_written(started: Option<u64>, rows: &[E]) -> bool {
    rows.iter().any(|row| matches!(row, E::RunBudgetOriginEvent { started_millis, .. } if Some(*started_millis) == started))
}

fn ask_answered(rows: &[E]) -> bool {
    rows.iter()
        .any(|row| matches!(row, E::AskAnsweredEvent { .. }))
}

fn is_drive_row(row: &E) -> bool {
    keeps_position(row) || matches!(row, E::StepStarted { .. })
}
