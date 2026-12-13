//! Deterministic simulation model: seeded run generation, oracle event
//! generation, and journal invariant verification for the VOPR-style storage
//! simulator.

use super::*;

use rand::SeedableRng;
use vb_core::{ActionId, SlotIdx, SlotValue, StepIdx, WorkflowDigest};
use vb_storage::JournalEvent;
use vb_storage::constants::DIGEST_BYTES;
use vb_storage::recovery::{RecoveryTerminalState, recover_snapshot_plus_tail};

const SEED_MIX: u64 = 0x9E37_79B9_7F4A_7C15;

pub(crate) fn rng_for(seed: u64) -> StdRng {
    StdRng::seed_from_u64(seed ^ SEED_MIX)
}

pub(crate) fn ensure(condition: bool, message: impl FnOnce() -> String) -> SimResult {
    if condition {
        Ok(())
    } else {
        Err(message().into())
    }
}

pub(crate) fn random_digest(rng: &mut StdRng) -> WorkflowDigest {
    let mut bytes = [0u8; DIGEST_BYTES];
    for byte in &mut bytes {
        *byte = rng.random::<u8>();
    }
    if let Some(first) = bytes.first_mut() {
        *first |= 1;
    }
    WorkflowDigest::from_bytes(bytes)
}

pub(crate) fn encode_slot_value(rng: &mut StdRng) -> SimResult<Option<Vec<u8>>> {
    let pick = rng.random_range(0u8..4u8);
    match pick {
        0 => Ok(None),
        1 => Ok(Some(postcard::to_allocvec(&SlotValue::Null)?)),
        2 => Ok(Some(postcard::to_allocvec(&SlotValue::Bool(
            rng.random_bool(0.5),
        ))?)),
        _ => Ok(Some(postcard::to_allocvec(&SlotValue::I64(
            rng.random::<i64>(),
        ))?)),
    }
}

/// Deterministic in-memory oracle and event generator for one simulated run.
pub(crate) struct SimulatedRun {
    pub(crate) seed: u64,
    pub(crate) run: RunId,
    workflow: WorkflowDigest,
    next_seq: u64,
    next_step: u16,
    next_action: u16,
    next_slot: u16,
    pending_action: Option<(ActionId, StepIdx)>,
    pending_wait: Option<StepIdx>,
    terminated: bool,
    pub(crate) snapshot_seq: Option<u64>,
    pub(crate) model_events: Vec<JournalEvent>,
}

impl SimulatedRun {
    pub(crate) fn new(seed: u64, run: RunId, rng: &mut StdRng) -> Self {
        Self {
            seed,
            run,
            workflow: random_digest(rng),
            next_seq: 0,
            next_step: 0,
            next_action: 1,
            next_slot: 0,
            pending_action: None,
            pending_wait: None,
            terminated: false,
            snapshot_seq: None,
            model_events: Vec::new(),
        }
    }

    fn alloc_seq(&mut self) -> SimResult<EventSeq> {
        let seq = self.next_seq;
        self.next_seq = self
            .next_seq
            .checked_add(1)
            .ok_or("simulated sequence overflow")?;
        Ok(EventSeq::new(seq))
    }

    fn next_valid_event(
        &mut self,
        rng: &mut StdRng,
        allow_terminal: bool,
    ) -> SimResult<Option<JournalEvent>> {
        if self.terminated {
            return Ok(None);
        }

        let event = if self.next_seq == 0 {
            let seq = self.alloc_seq()?;
            JournalEvent::RunAccepted {
                run: self.run,
                seq,
                workflow: self.workflow,
            }
        } else if let Some((action, step)) = self.pending_action.take() {
            let seq = self.alloc_seq()?;
            if rng.random_bool(0.75) {
                JournalEvent::ActionCompletedEvent {
                    run: self.run,
                    seq,
                    step,
                    action,
                    attempt: 1,
                }
            } else {
                JournalEvent::ActionFailedEvent {
                    run: self.run,
                    seq,
                    step,
                    action,
                    attempt: 1,
                }
            }
        } else if let Some(step) = self.pending_wait.take() {
            let seq = self.alloc_seq()?;
            JournalEvent::WaitResolvedEvent {
                run: self.run,
                seq,
                step,
                attempt: 1,
            }
        } else if allow_terminal && self.next_seq >= 4 && rng.random_bool(0.25) {
            self.terminated = true;
            let seq = self.alloc_seq()?;
            if rng.random_bool(0.7) {
                JournalEvent::RunFinished {
                    run: self.run,
                    seq,
                    result: SlotIdx::new(self.next_slot.saturating_sub(1)),
                    attempt: 1,
                }
            } else {
                JournalEvent::RunCancelled {
                    run: self.run,
                    seq,
                    attempt: 1,
                    reason: if rng.random_bool(0.5) {
                        Some(format!("vopr-cancel-seed-{}", self.seed))
                    } else {
                        None
                    },
                }
            }
        } else {
            self.generate_mid_run_event(rng)?
        };

        ensure(event.is_valid(), || {
            format!(
                "seed {} generated structurally invalid event: {event:?}",
                self.seed
            )
        })?;
        Ok(Some(event))
    }

    fn generate_mid_run_event(&mut self, rng: &mut StdRng) -> SimResult<JournalEvent> {
        let seq = self.alloc_seq()?;
        let kind_pick = rng.random_range(0u8..6u8);
        match kind_pick {
            0 => {
                let step = StepIdx::new(self.next_step);
                self.next_step = self.next_step.saturating_add(1);
                Ok(JournalEvent::StepStarted {
                    run: self.run,
                    seq,
                    step,
                    attempt: 1,
                })
            }
            1 => {
                let step = StepIdx::new(self.next_step.saturating_sub(1));
                let output = SlotIdx::new(self.next_slot);
                self.next_slot = self.next_slot.saturating_add(1);
                Ok(JournalEvent::StepSucceeded {
                    run: self.run,
                    seq,
                    step,
                    output,
                })
            }
            2 => {
                let step = StepIdx::new(self.next_step.saturating_sub(1));
                Ok(JournalEvent::StepFailed {
                    run: self.run,
                    seq,
                    step,
                    attempt: 1,
                })
            }
            3 => {
                let slot = SlotIdx::new(self.next_slot);
                self.next_slot = self.next_slot.saturating_add(1);
                let value = encode_slot_value(rng)?;
                Ok(JournalEvent::SlotWrittenEvent {
                    run: self.run,
                    seq,
                    slot,
                    value,
                    extra: None,
                    attempt: 1,
                })
            }
            4 => {
                let step = StepIdx::new(self.next_step.saturating_sub(1));
                let action = ActionId::new(self.next_action);
                self.next_action = self.next_action.saturating_add(1);
                self.pending_action = Some((action, step));
                Ok(JournalEvent::ActionScheduled {
                    run: self.run,
                    seq,
                    step,
                    action,
                    attempt: 1,
                })
            }
            _ => {
                let step = StepIdx::new(self.next_step.saturating_sub(1));
                self.pending_wait = Some(step);
                Ok(JournalEvent::WaitScheduledEvent {
                    run: self.run,
                    seq,
                    step,
                    attempt: 1,
                })
            }
        }
    }

    pub(crate) fn make_snapshot_at_head(&self) -> Option<RunSnapshot> {
        let last_seq = self.next_seq.checked_sub(1)?;
        let slot_byte = u8::try_from(self.next_slot.min(u16::from(u8::MAX))).ok()?;
        Some(RunSnapshot {
            run: self.run,
            seq: EventSeq::new(last_seq),
            workflow: self.workflow,
            slots: vec![0, slot_byte],
            taint: vec![0, 0],
        })
    }
}

pub(crate) fn verify_run_invariants(journal: &FjallJournal, sim: &SimulatedRun) -> SimResult {
    let full = journal.events_for_run_full(sim.run)?;
    ensure(full.len() == sim.model_events.len(), || {
        format!(
            "seed {} run {:?}: full event count {} != model {}",
            sim.seed,
            sim.run,
            full.len(),
            sim.model_events.len()
        )
    })?;

    for (idx, event) in full.iter().enumerate() {
        let expected_seq = u64::try_from(idx)?;
        ensure(event.run_id() == sim.run, || {
            format!(
                "seed {} run {:?}: event at idx {idx} had wrong run_id {:?}",
                sim.seed,
                sim.run,
                event.run_id()
            )
        })?;
        ensure(event.seq().get() == expected_seq, || {
            format!(
                "seed {} run {:?}: non-monotonic seq {} at idx {idx}",
                sim.seed,
                sim.run,
                event.seq().get()
            )
        })?;
    }

    ensure(full == sim.model_events, || {
        format!(
            "seed {} run {:?}: full journal events diverged from deterministic model",
            sim.seed, sim.run
        )
    })?;

    if !sim.model_events.is_empty() {
        let mut full_tracker = ActionReplayTracker::new();
        let recovered = recover_full_journal(journal, sim.run, &mut full_tracker, &[], &[])?;
        ensure(recovered == sim.model_events, || {
            format!(
                "seed {} run {:?}: recover_full_journal diverged from model",
                sim.seed, sim.run
            )
        })?;

        // Independent ground truth: the simulator's own sequence counter and
        // terminal event, not a re-derivation over the same event vector.
        let expected_last_seq = sim.next_seq.checked_sub(1).map(EventSeq::new);
        ensure(expected_last_seq.is_some(), || {
            format!(
                "seed {} run {:?}: simulated sequence counter underflow",
                sim.seed, sim.run
            )
        })?;
        let Some(expected_last_seq) = expected_last_seq else {
            return Ok(());
        };
        let recovered_seed = recover_runtime_frame_seed_from_events(&recovered)?;
        ensure(
            recovered_seed.summary.last_seq == expected_last_seq,
            || {
                format!(
                    "seed {} run {:?}: recovered last_seq {} != simulated last_seq {}",
                    sim.seed,
                    sim.run,
                    recovered_seed.summary.last_seq.get(),
                    expected_last_seq.get()
                )
            },
        )?;
        let expected_terminal = if sim.terminated {
            match sim.model_events.last() {
                Some(JournalEvent::RunFinished { result, .. }) => {
                    Some(RecoveryTerminalState::Finished { result: *result })
                }
                Some(JournalEvent::RunCancelled { .. }) => Some(RecoveryTerminalState::Cancelled),
                _ => None,
            }
        } else {
            None
        };
        ensure(
            recovered_seed.summary.terminal == expected_terminal,
            || {
                format!(
                    "seed {} run {:?}: recovered terminal {:?} != simulated terminal {:?}",
                    sim.seed,
                    sim.run,
                    recovered_seed.summary.terminal,
                    expected_terminal
                )
            },
        )?;
    }

    if let Some(snap_seq) = sim.snapshot_seq {
        let snap = load_snapshot(journal, sim.run, EventSeq::new(snap_seq))?;
        ensure(snap.run == sim.run && snap.seq.get() == snap_seq, || {
            format!(
                "seed {} run {:?}: loaded snapshot identity mismatch ({:?}, {})",
                sim.seed,
                sim.run,
                snap.run,
                snap.seq.get()
            )
        })?;

        let tail = journal.events_for_run(sim.run)?;
        let pre_len = usize::try_from(snap_seq)?
            .checked_add(1)
            .ok_or("pre-snapshot length overflow")?;
        let expected_tail = full
            .get(pre_len..)
            .ok_or("full journal shorter than snapshot watermark")?;
        ensure(tail.as_slice() == expected_tail, || {
            format!(
                "seed {} run {:?}: events_for_run tail mismatch after snapshot seq {snap_seq}",
                sim.seed, sim.run
            )
        })?;

        let mut tail_tracker = ActionReplayTracker::new();
        let replayed_tail = recover_snapshot_plus_tail(&snap, &tail, &mut tail_tracker, &[])?;
        ensure(replayed_tail.as_slice() == expected_tail, || {
            format!(
                "seed {} run {:?}: recover_snapshot_plus_tail diverged from full-journal slice",
                sim.seed, sim.run
            )
        })?;
    }

    Ok(())
}

pub(crate) fn append_with_mode(
    journal: &FjallJournal,
    sim: &mut SimulatedRun,
    rng: &mut StdRng,
    count: usize,
    allow_terminal: bool,
) -> SimResult {
    let mut staged = Vec::with_capacity(count);
    for _ in 0..count {
        if let Some(event) = sim.next_valid_event(rng, allow_terminal)? {
            staged.push(event);
        } else {
            break;
        }
    }
    if staged.is_empty() {
        return Ok(());
    }

    let mode = rng.random_range(0u8..10u8);
    if mode == 0 {
        journal.append_strict_batch(&staged)?;
    } else if mode == 1 && staged.len() == 1 {
        if let Some(single) = staged.first() {
            journal.append_strict(single)?;
        }
    } else {
        for event in &staged {
            journal.append_journaled(event)?;
        }
    }

    sim.model_events.extend(staged);
    Ok(())
}
