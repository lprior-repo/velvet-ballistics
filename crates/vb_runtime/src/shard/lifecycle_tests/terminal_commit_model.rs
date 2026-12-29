use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use proptest::test_runner::{TestCaseError, TestCaseResult};
use proptest::{prop_assert, prop_assert_eq};
use vb_core::manual_gate::{
    ApproverId, ApproverRole, GateDecision, GateDecisionInput, GateDigest, GateId,
    GateOutcomeRecord, ManualGate, RiskClass, SeparationOfDuties,
};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

use super::*;
use crate::RuntimeResult;
use crate::journal::{RuntimeJournal, StorageRuntimeJournal};
use crate::shard::RetryWithheld;
use crate::shard::helpers::timer::with_test_time;
use crate::shard::types::{RunState, RuntimeState};

type Case<T = ()> = Result<T, TestCaseError>;

const FULL: RuntimeError = RuntimeError::JournalFull { capacity: 0 };
const GATE: GateId = GateId::new(7);
const ACTION: ActionId = ActionId::new(0);

/// A real Fjall journal that can refuse the next batch holding a RunFailed.
struct FailureJournal {
    inner: StorageRuntimeJournal,
    offered: Mutex<Vec<String>>,
    refuse: AtomicBool,
}

impl FailureJournal {
    fn offer(&self, prefix: &str, events: &[RuntimeJournalEvent]) -> RuntimeResult<()> {
        if !events
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::RunFailed { .. }))
        {
            return Ok(());
        }
        let mut batch = String::from(prefix);
        for event in events {
            batch.push_str(match event {
                RuntimeJournalEvent::ActionFailed { .. } => "A",
                RuntimeJournalEvent::AskTimedOut { .. } => "T",
                RuntimeJournalEvent::RunFailed { .. } => "F",
                RuntimeJournalEvent::RetryCheckpoint { .. } => "K",
                RuntimeJournalEvent::StepStarted { .. }
                | RuntimeJournalEvent::SlotWritten { .. }
                | RuntimeJournalEvent::StepSucceeded { .. } => "E",
                _ => "?",
            });
        }
        self.offered
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(squeeze_evidence(&batch));
        if self.refuse.load(Ordering::SeqCst) {
            return Err(FULL);
        }
        Ok(())
    }
}

/// Step evidence of any length is one letter in the model.
fn squeeze_evidence(batch: &str) -> String {
    let mut out = String::new();
    for code in batch.chars() {
        if code != 'E' || !out.ends_with('E') {
            out.push(code);
        }
    }
    out
}

impl RuntimeJournal for FailureJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }
    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }
    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }
    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }
    fn append_sequenced(&self, event: RuntimeJournalEvent, seq: EventSeq) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }
    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.offer("", events)?;
        self.inner.append_sequenced_batch(events, seq)
    }
    fn append_gate_opened_strict(
        &self,
        gate: ManualGate,
        opened_at_ms: u64,
        requester: ApproverId,
        seq: EventSeq,
    ) -> RuntimeResult<()> {
        self.inner
            .append_gate_opened_strict(gate, opened_at_ms, requester, seq)
    }
    fn append_gate_decision_failing_run_strict(
        &self,
        record: GateOutcomeRecord,
        seq: EventSeq,
        failure: &[RuntimeJournalEvent],
    ) -> RuntimeResult<()> {
        self.offer("D", failure)?;
        self.inner
            .append_gate_decision_failing_run_strict(record, seq, failure)
    }
    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
}

/// What a refused failure must leave exactly as it was.
#[derive(Debug, PartialEq)]
pub(super) struct Live {
    state: Option<RunState>,
    runtime: Option<RuntimeState>,
    checked_out: bool,
    timer: Option<crate::shard::types::PendingTimer>,
    action: Option<ActionTicket>,
    ask: bool,
    gate: Option<GateId>,
    quota: u64,
    seq: EventSeq,
    counters: crate::counters::CounterSnapshot,
    trace: Vec<TraceEvent>,
    withheld: Option<RetryWithheld>,
}

pub(super) fn live(shard: &Shard, run: RunId) -> Live {
    Live {
        state: shard.run_state_get(run).cloned(),
        runtime: shard.runtime_state_get(run),
        checked_out: shard.checked_out_run_contains(run),
        timer: shard.pending_timer_get(run),
        action: shard.pending_action_get(run),
        ask: shard.pending_ask_authorities.contains_key(&run),
        gate: shard.open_gate_for(run),
        quota: shard.global_cost_usage(),
        seq: shard.journal_sequence_for(run),
        counters: shard.counters().snapshot(),
        trace: shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity()),
        withheld: shard.retry_withheld(run),
    }
}

/// Step 0 writes the integer 0 to slot 1 and step 1 is the node under test.
fn workflow(path: &str) -> Case<CompiledWorkflow> {
    let node = |index: u16, kind, output: Option<u16>, next: Option<u16>| {
        vb_core::workflow::node(
            StepIdx::new(index),
            kind,
            output.map(SlotIdx::new),
            next.map(StepIdx::new),
        )
    };
    let action = CompiledNodeKind::Do {
        action: ACTION,
        input: SlotIdx::new(1),
    };
    let mut tested = match path {
        "drive" => node(
            1,
            // The integer input is no condition, so the drive fails after its evidence.
            CompiledNodeKind::ChooseSlot {
                branches: Box::from([vb_core::workflow::SlotBranch {
                    condition: SlotIdx::ZERO,
                    target: StepIdx::new(2),
                }]),
                otherwise: vb_core::workflow::BranchContinuation::Target(StepIdx::new(2)),
            },
            None,
            None,
        ),
        "ask" => node(
            1,
            CompiledNodeKind::Ask {
                prompt: SlotIdx::new(1),
                timeout_slot: Some(SlotIdx::new(1)).into(),
            },
            Some(2),
            Some(2),
        ),
        "wait" => node(
            1,
            CompiledNodeKind::WaitUntil {
                deadline_slot: SlotIdx::new(1),
            },
            None,
            None,
        ),
        _ => node(1, action, Some(2), Some(2)),
    };
    tested.retry = (path == "retry").then_some(vb_core::workflow::CompiledRetryPolicy {
        max_attempts: 3,
        delay_ms: 0,
    });
    let mut parts = suspended_workflow()
        .ok_or_else(|| TestCaseError::fail("workflow template"))?
        .to_parts();
    if path != "drive" {
        // No step reads it. A run of a plan without such an input may not hold the large blob.
        parts.input_slots = Box::from([vb_core::CompiledInputSlot {
            slot: SlotIdx::new(3),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]);
    }
    parts.constants = Box::from([ConstValue::I64(0)]);
    parts.slot_count = 4;
    let finish = |index: u16, result: u16| {
        node(
            index,
            CompiledNodeKind::Finish {
                result: SlotIdx::new(result),
            },
            None,
            None,
        )
    };
    let mut nodes = vec![
        node(
            0,
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(1),
            Some(1),
        ),
        tested,
    ];
    match path {
        "wait" => {}
        "drive" => nodes.push(finish(2, 1)),
        "ask" => nodes.extend([
            node(
                2,
                CompiledNodeKind::AskResume {
                    answer: SlotIdx::new(2),
                },
                None,
                Some(3),
            ),
            finish(3, 2),
        ]),
        _ => nodes.push(finish(2, 2)),
    }
    parts.nodes = nodes.into_boxed_slice();
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

struct Replay {
    shard: Shard,
    journal: Arc<FailureJournal>,
    db: Arc<FjallJournal>,
    run: RunId,
    path: String,
}

impl Replay {
    /// Builds a run and drives it to where `path` ends it in failure.
    fn new(db: &Arc<FjallJournal>, run: RunId, path: &str, checkpoint: &str) -> Case<Self> {
        let journal = Arc::new(FailureJournal {
            inner: StorageRuntimeJournal::journaled(db.clone()),
            offered: Mutex::default(),
            refuse: AtomicBool::new(false),
        });
        let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
        let workflow = workflow(path)?;
        let mut state = crate::shard::helpers::make_run_state(workflow, run)
            .ok_or_else(|| TestCaseError::fail("run state"))?;
        state.store = vb_core::value_store::ValueStore::with_max_slots(
            state.workflow.resource_contract().max_slots,
        );
        if path == "drive" {
            state
                .frame
                .write_slot(SlotIdx::ZERO, SlotValue::I64(0))
                .map_err(TestCaseError::from)?;
        }
        state.action_contracts = crate::shard::tests::test_fixtures::contracts_through(ACTION);
        if checkpoint != "no_admission" {
            state.admission = Some(crate::admission::RunAdmission::with_budget(
                state.workflow.digest(),
                run,
                crate::shard::tests::test_fixtures::contract_capability_for(ACTION),
                vb_core::RuntimePolicy::Relaxed,
                journal_bytes_budget(u64::MAX),
            ));
        }
        if checkpoint == "exhausted" {
            state.run_attempt = core::num::NonZeroU16::MAX;
        }
        if checkpoint == "unencodable" {
            let limit = usize::try_from(vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES)
                .map_err(|_| TestCaseError::fail("limit"))?;
            // One legal blob: the contract allows 16 MiB, a journal record 1 MiB.
            state.store.insert_blob(vec![1_u8; limit])?;
        }
        shard.append_journal_event(RuntimeJournalEvent::RunSubmitted {
            run,
            workflow: state.workflow.digest(),
        })?;
        shard.admit_run_state(run, state, RuntimeState::Running)?;
        shard.charge_admission_quota(run, None, 7)?;
        let mut replay = Self {
            shard,
            journal,
            db: db.clone(),
            run,
            path: path.to_owned(),
        };
        replay.approach()?;
        if checkpoint == "history" {
            replay.fill_history()?;
        } else if checkpoint == "state" {
            // Dispatch with valid authority, then present capture with another run's admission.
            let state = replay
                .shard
                .run_state_get_mut(run)
                .ok_or_else(|| TestCaseError::fail("missing live run"))?;
            state.admission = Some(crate::admission::RunAdmission::new(
                state.workflow.digest(),
                RunId::new(1),
                crate::shard::tests::test_fixtures::contract_capability_for(ACTION),
                vb_core::RuntimePolicy::Relaxed,
            ));
        }
        Ok(replay)
    }

    // Keep the full Fjall reader's contiguous prefix. A seeded cursor alone
    // would leave a gap between the dispatch and the terminal batch.
    fn fill_history(&mut self) -> Case {
        let run = self.run;
        let mut next = self.shard.journal_sequence_for(run).get();
        // Leave space for the complete drive evidence and failure, but not a new drive.
        let held = vb_storage::MAX_RUN_EVENTS - 20;
        while next < held {
            let end = (next + 4096).min(held);
            let rows: Vec<_> = (next..end)
                .map(|seq| JournalEvent::StepStarted {
                    run,
                    seq: EventSeq::new(seq),
                    step: StepIdx::ZERO,
                    attempt: 1,
                })
                .collect();
            self.db.append_strict_batch(&rows)?;
            next = end;
        }
        self.shard.seed_journal_sequence(run, EventSeq::new(held))?;
        prop_assert!(!self.shard.history_has_room(run));
        Ok(())
    }

    fn approach(&mut self) -> Case {
        let run = self.run;
        match self.path.as_str() {
            "action" | "retry" | "ask" | "command" | "wait" => {
                if let Some(state) = self.shard.run_state_get_mut(run)
                    && state.admission.is_none()
                {
                    // Dispatch needs the grant; the admission is lost afterwards.
                    state.admission = Some(crate::admission::RunAdmission::new(
                        state.workflow.digest(),
                        run,
                        crate::shard::tests::test_fixtures::contract_capability_for(ACTION),
                        vb_core::RuntimePolicy::Relaxed,
                    ));
                    self.shard.drive_run(run)?;
                    if let Some(state) = self.shard.run_state_get_mut(run) {
                        state.admission = None;
                    }
                } else {
                    self.shard.drive_run(run)?;
                }
            }
            "gate" => self
                .shard
                .open_gate(gate(run)?, 0, person("bob")?)
                .map_err(TestCaseError::from)?,
            // A refused drive leaves the run resumable, so it starts that way.
            "drive" => self
                .shard
                .apply(run, crate::shard::RuntimeEvent::ResumeRollback)?,
            _ => {}
        }
        Ok(())
    }

    /// Sets the journal budget so that the path's own events just fit, or so
    /// that at most RunFailed does.
    fn limit_budget(&mut self, budget: &str) -> Case {
        let (run, seq) = (self.run, self.shard.journal_sequence_for(self.run));
        let Some(state) = self.shard.run_state_get(run) else {
            return Err(TestCaseError::fail("no live run"));
        };
        let failed = RuntimeJournalEvent::RunFailed {
            run,
            attempt: state.run_attempt.get(),
        };
        let mut events = vec![failed.clone()];
        if budget == "fits" && self.path == "retry" {
            events.insert(
                0,
                RuntimeJournalEvent::ActionFailed {
                    run,
                    step: StepIdx::new(1),
                    action: ACTION,
                    attempt: 1,
                },
            );
        }
        let room = crate::journal::charged_batch_bytes(self.journal.as_ref(), &events, seq)?;
        let mut limit = state.journal_bytes_written + room;
        if budget == "fits" && self.path != "retry" {
            limit = u64::MAX;
        } else if matches!(self.path.as_str(), "expiry" | "wait") {
            limit -= 1;
        }
        let state = self
            .shard
            .run_state_get_mut(run)
            .ok_or_else(|| TestCaseError::fail("no live run"))?;
        if let Some(admission) = state.admission.take() {
            state.admission = Some(admission.with_attached_budget(journal_bytes_budget(limit)));
        }
        Ok(())
    }

    fn fail(&mut self) -> RuntimeResult<()> {
        let run = self.run;
        let ticket = self.shard.pending_action_get(run);
        match (self.path.as_str(), ticket) {
            ("expiry", _) => self.shard.apply_lifetime_expiry(run, 10),
            ("drive", _) => self.shard.drive_run(run),
            ("action", Some(ticket)) => self
                .shard
                .handle_action_failure(ticket, ActionFailureCode::Rejected.into()),
            ("retry", Some(ticket)) => self
                .shard
                .handle_action_failure(ticket, ActionFailureCode::Timeout.into()),
            ("command", Some(ticket)) => {
                let value = SlotValue::I64(9);
                let output = ActionOutputReady {
                    output_slot: SlotIdx::new(2),
                    value,
                    taint: Taint::Clean,
                    encoded_len: 2, // postcard: one tag byte, one zigzag byte
                };
                self.shard.apply_action_completion(ticket, output)
            }
            ("ask" | "wait", _) => {
                let timer = self
                    .shard
                    .pending_timer_get(run)
                    .ok_or(RuntimeError::InvalidTimerFire)?;
                self.shard
                    .handle_timer(run, timer.generation, timer.deadline, timer.kind)
            }
            ("gate", _) => {
                let input = denial().map_err(|_| RuntimeError::InvalidGateDecisionRecord)?;
                self.shard.submit_gate_decision(run, input).map(|_| ())
            }
            _ => Err(RuntimeError::InvalidActionCompletion),
        }
    }

    fn durable(&self) -> Case<Vec<JournalEvent>> {
        Ok(self.db.events_for_run_full(self.run)?)
    }

    fn take_offered(&self) -> Case<Vec<String>> {
        Ok(std::mem::take(
            &mut *self
                .journal
                .offered
                .lock()
                .map_err(|_| TestCaseError::fail("offered batches"))?,
        ))
    }
}

fn person(name: &str) -> Case<ApproverId> {
    ApproverId::new(name.to_owned()).ok_or_else(|| TestCaseError::fail("approver"))
}

fn role() -> Case<ApproverRole> {
    ApproverRole::new("deploy-approver".to_owned()).ok_or_else(|| TestCaseError::fail("role"))
}

fn gate(run: RunId) -> Case<ManualGate> {
    Ok(ManualGate {
        id: GATE,
        run,
        action: ActionId::new(9),
        risk: RiskClass::High,
        compensatable: false,
        required_role: role()?,
        separation_of_duties: SeparationOfDuties::DistinctFromRequester,
        evidence_bundle_digest: GateDigest::from_bytes([1; 32]),
        prompt_digest: GateDigest::from_bytes([2; 32]),
        timeout_ms: 1_000,
        escalation_policy_digest: GateDigest::from_bytes([3; 32]),
        break_glass_allowed: true,
        approval_reason_required: true,
    })
}

fn denial() -> Case<GateDecisionInput> {
    Ok(GateDecisionInput {
        gate: GATE,
        decision: GateDecision::Deny,
        approver: person("alice")?,
        approver_role: role()?,
        requester: person("bob")?,
        reason: Some("not this week".to_owned()),
        evidence_shown: true,
        evidence_bundle_digest: GateDigest::from_bytes([1; 32]),
        delegated_to: None,
        break_glass_justification: None,
        decided_at_ms: 500,
    })
}

fn storage_codes(events: &[JournalEvent]) -> String {
    squeeze_evidence(
        &events
            .iter()
            .map(|event| match event {
                JournalEvent::ActionFailedEvent { .. } => 'A',
                JournalEvent::AskTimedOutEvent { .. } => 'T',
                JournalEvent::GateDecisionEvent { .. } => 'D',
                JournalEvent::RunFailedEvent { .. } => 'F',
                JournalEvent::RetryCheckpoint { .. } => 'K',
                JournalEvent::StepStarted { .. }
                | JournalEvent::SlotWrittenEvent { .. }
                | JournalEvent::StepSucceeded { .. } => 'E',
                _ => '?',
            })
            .collect::<String>(),
    )
}

fn reason_name(reason: Option<RetryWithheld>) -> &'static str {
    match reason {
        None => "none",
        Some(RetryWithheld::NoAdmission) => "no_admission",
        Some(RetryWithheld::AttemptsExhausted) => "exhausted",
        Some(RetryWithheld::Unencodable) => "unencodable",
        Some(RetryWithheld::StepNotRetryable) => "step",
        Some(RetryWithheld::StateRejected) => "state",
        Some(RetryWithheld::HistoryFull) => "history",
    }
}

/// The checkpoint names RunFailed as the event before it and restores the run.
fn check_checkpoint(rows: &[JournalEvent], before: &RunState) -> TestCaseResult {
    let [
        ..,
        JournalEvent::RunFailedEvent { seq: failed, .. },
        JournalEvent::RetryCheckpoint { payload, step, .. },
    ] = rows
    else {
        return Err(TestCaseError::fail("RunFailed and its checkpoint"));
    };
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
    prop_assert_eq!(checkpoint.prior_seq, failed.get());
    let (restored, attempt, retry_step, _) = checkpoint.restore(
        before.workflow.clone(),
        before.workflow.digest(),
        &before.action_contracts,
    )?;
    prop_assert_eq!((attempt.get(), retry_step), (2, *step));
    prop_assert_eq!(
        restored.journal_bytes_written,
        before.journal_bytes_written
            + rows
                .iter()
                .map(crate::journal::storage_event_bytes)
                .sum::<RuntimeResult<u64>>()?
    );
    Ok(())
}

fn check_accepted(
    replay: &mut Replay,
    before: &Live,
    batch: &str,
    reason: &str,
    over_gate: bool,
) -> TestCaseResult {
    let prior = replay.durable()?;
    let outcome = replay.fail();
    if over_gate {
        prop_assert_eq!(
            outcome,
            Err(RuntimeError::GateJournalBudgetExceeded { gate: GATE })
        );
    } else {
        prop_assert_eq!(outcome, Ok(()));
    }
    prop_assert_eq!(replay.take_offered()?, vec![batch.to_owned()], "one batch");
    let rows = replay.durable()?;
    let written = rows
        .strip_prefix(prior.as_slice())
        .ok_or_else(|| TestCaseError::fail("durable prefix changed"))?;
    prop_assert_eq!(storage_codes(written), batch);
    let (shard, run) = (&replay.shard, replay.run);
    prop_assert_eq!(reason_name(shard.retry_withheld(run)), reason);
    let after = live(shard, run);
    prop_assert_eq!(
        (after.state, after.runtime, after.timer, after.action),
        (None, None, None, None)
    );
    prop_assert_eq!(
        (after.checked_out, after.ask, after.gate, after.quota),
        (false, false, None, 0)
    );
    prop_assert_eq!(after.counters.runs_failed, before.counters.runs_failed + 1);
    prop_assert!(shard.terminal_runs_contains(run));
    if batch.ends_with('K') {
        let state = before
            .state
            .as_ref()
            .ok_or_else(|| TestCaseError::fail("no state before the failure"))?;
        check_checkpoint(written, state)?;
    }
    Ok(())
}

fn replay_commit(db: &Arc<FjallJournal>, run: RunId, fields: &[&str]) -> TestCaseResult {
    let &[
        path,
        budget,
        checkpoint,
        journal,
        result,
        offered,
        writes,
        reason,
    ] = fields
    else {
        return Err(TestCaseError::fail(format!("commit row {fields:?}")));
    };
    let mut replay = Replay::new(db, run, path, checkpoint)?;
    replay.limit_budget(budget)?;
    prop_assert!(replay.take_offered()?.is_empty());
    let before = live(&replay.shard, run);
    let over_gate = path == "gate" && budget == "over";
    match (journal, result) {
        ("accept", "Ok") => {
            prop_assert_eq!(offered, writes);
            check_accepted(&mut replay, &before, writes, reason, over_gate)
        }
        ("refuse", "Full") => {
            prop_assert_eq!((writes, reason), ("", "none"));
            let prior = replay.durable()?;
            replay.journal.refuse.store(true, Ordering::SeqCst);
            prop_assert_eq!(replay.fail(), Err(FULL));
            prop_assert_eq!(replay.take_offered()?, vec![offered.to_owned()]);
            prop_assert_eq!(
                live(&replay.shard, run),
                before,
                "a refusal changes nothing"
            );
            prop_assert_eq!(replay.durable()?, prior);
            // Heal, then the same failure commits.
            replay.journal.refuse.store(false, Ordering::SeqCst);
            let before = live(&replay.shard, run);
            let reason = if checkpoint == "ready" {
                "none"
            } else {
                checkpoint
            };
            check_accepted(&mut replay, &before, offered, reason, over_gate)
        }
        _ => Err(TestCaseError::fail(format!("outcome {fields:?}"))),
    }
}

/// A recovered shard restores the highest journaled fence and mints the next.
fn replay_mint(highest: &str, next: &str) -> TestCaseResult {
    let run = RunId::new(1);
    let (highest, next): (u64, u64) = (highest.parse()?, next.parse()?);
    let mut events: Vec<_> = (1..=highest)
        .map(|fencing_token| JournalEvent::ActionAbandoned {
            run,
            seq: EventSeq::new(fencing_token),
            ticket: ActionTicket {
                run,
                step: StepIdx::ZERO,
                seq: SeqNo::new(0),
                action: ACTION,
                run_attempt: 1,
                attempt: 1,
                idempotency_key: 0,
                capacity: 1,
                fencing_token,
            },
        })
        .collect();
    events.reverse();
    let mut recovered = crate::shard::fencing::FencingTokens::new();
    recovered.restore(run, crate::recovery::recover_highest_fencing_token(&events));
    prop_assert_eq!(recovered.prepare_mint(run)?, next);
    Ok(())
}

#[test]
fn terminal_commit_replays_tlc_commits() -> TestCaseResult {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut commits = 0_u64;
    let mut mints = 0_u64;
    with_test_time(
        std::time::Instant::now(),
        Some(1_000),
        || -> TestCaseResult {
            for row in include_str!("../../../tests/fixtures/terminal_commit.txt").lines() {
                let fields: Vec<&str> = row.split('|').collect();
                match fields.as_slice() {
                    ["commit", rest @ ..] => {
                        commits += 1;
                        replay_commit(&db, RunId::new(80_200 + commits), rest)
                    }
                    ["mint", highest, next] => {
                        mints += 1;
                        replay_mint(highest, next)
                    }
                    _ => Err(TestCaseError::fail("unknown row")),
                }
                .map_err(|error| TestCaseError::fail(format!("{row}: {error}")))?;
            }
            Ok(())
        },
    )?;
    prop_assert_eq!((commits, mints), (142, 3));
    Ok(())
}
