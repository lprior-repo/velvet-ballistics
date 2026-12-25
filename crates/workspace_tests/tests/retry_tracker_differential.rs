#![forbid(unsafe_code)]
//! Exercise the actual tracker source and the executable mirror imported by
//! PO-VERUS-020. The shared timer and key checks need independent expectations.
use retry_timer::RetryTimerV1;
use vb_core::action::compute_action_idempotency_key;
use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx, Taint, WorkflowDigest};
use vb_storage::recovery::{RecoveryError, RecoveryResult};
pub use vb_storage::{EventSeq, JournalEvent, retry_timer};

#[path = "../../vb_storage/src/recovery/types/replay.rs"]
#[allow(dead_code)]
pub mod actual;
#[path = "../../../verification/verus/production_inner/action_replay_tracker_production.rs"]
pub mod mirror;

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Apply,
    Duplicate,
    Blocked(u16, u16),
    Unexpected(String),
    Diverged(u16, String),
}

fn actual_outcome(result: RecoveryResult<actual::ActionReplayEffect>) -> Outcome {
    match result {
        Ok(actual::ActionReplayEffect::Apply) => Outcome::Apply,
        Ok(actual::ActionReplayEffect::Duplicate) => Outcome::Duplicate,
        Err(RecoveryError::NonIdempotentActionBlocked { action, step }) => {
            Outcome::Blocked(action.get(), step.get())
        }
        Err(RecoveryError::ReplayDivergence { step, detail }) => {
            Outcome::Diverged(step.get(), detail)
        }
        Err(error) => Outcome::Unexpected(format!("{error:?}")),
    }
}

fn mirror_outcome(result: mirror::RecoveryResult<mirror::ActionReplayEffect>) -> Outcome {
    match result {
        Ok(mirror::ActionReplayEffect::Apply) => Outcome::Apply,
        Ok(mirror::ActionReplayEffect::Duplicate) => Outcome::Duplicate,
        Err(mirror::RecoveryError::NonIdempotentActionBlocked { action, step }) => {
            Outcome::Blocked(action.get(), step.get())
        }
        Err(mirror::RecoveryError::ReplayDivergence { step, detail }) => {
            Outcome::Diverged(step.get(), detail)
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Request {
    ticket: ActionTicket,
    input: u16,
    output: u16,
    abi: [u8; 32],
}

impl Request {
    fn new(action: u16, step: u16) -> Self {
        let run = RunId::new(u64::MAX);
        let seq = SeqNo::new(u64::from(step));
        let action = ActionId::new(action);
        Self {
            ticket: ActionTicket {
                run,
                seq,
                step: StepIdx::new(step),
                action,
                run_attempt: 1,
                attempt: 1,
                capacity: 2,
                fencing_token: 1,
                idempotency_key: compute_action_idempotency_key(run, 1, seq, action),
            },
            input: 0,
            output: 1,
            abi: [8; 32],
        }
    }

    fn mirrored(self) -> mirror::ActionTicket {
        let t = self.ticket;
        mirror::ActionTicket {
            run: t.run,
            seq: t.seq,
            run_attempt: t.run_attempt,
            attempt: t.attempt,
            capacity: t.capacity,
            fencing_token: t.fencing_token,
            idempotency_key: t.idempotency_key,
            action: mirror::ActionId::new(t.action.get()),
            step: mirror::StepIdx::new(t.step.get()),
        }
    }

    fn retry(mut self) -> Self {
        self.ticket.attempt = 2;
        self.ticket.fencing_token = u64::MAX;
        self
    }

    fn changed(mut self, mask: u16, rekey: bool) -> Self {
        let t = &mut self.ticket;
        if mask & 1 != 0 {
            t.attempt = 1;
        }
        if mask & 2 != 0 {
            t.capacity = 3;
        }
        if mask & 4 != 0 {
            t.seq = SeqNo::new(u64::MAX);
        }
        if mask & 8 != 0 {
            t.run_attempt = 2;
        }
        if mask & 32 != 0 {
            self.input = 2;
        }
        if mask & 64 != 0 {
            self.output = 3;
        }
        if mask & 128 != 0 {
            self.abi = [9; 32];
        }
        if mask & 256 != 0 {
            t.run = RunId::new(2);
        }
        if rekey {
            t.idempotency_key =
                compute_action_idempotency_key(t.run, t.run_attempt, t.seq, t.action);
        }
        if mask & 16 != 0 {
            t.idempotency_key ^= 1 << 127;
        }
        self
    }

    fn timer(self) -> RetryTimerV1 {
        RetryTimerV1 {
            version: 1,
            failed_ticket: self.ticket,
            next_attempt: 2,
            generation: 1,
            scheduled_unix_ms: 10,
            deadline_unix_ms: 11,
            checkpoint: vec![1],
            checkpoint_digest: *blake3::hash(&[1]).as_bytes(),
        }
    }

    fn divergence(self, detail: &str) -> Outcome {
        Outcome::Diverged(self.ticket.step.get(), detail.into())
    }
}

#[derive(Clone, Default)]
struct Pair {
    rust: actual::ActionReplayTracker,
    model: mirror::ActionReplayTracker,
}

impl Pair {
    #[track_caller]
    fn schedule(&mut self, r: Request, expected: Outcome) {
        let a = self.rust.mark_scheduled_ticket_effect(
            r.ticket,
            SlotIdx::new(r.input),
            SlotIdx::new(r.output),
            WorkflowDigest::from_bytes(r.abi),
        );
        let b = self.model.mark_scheduled_ticket_effect(
            r.mirrored(),
            mirror::SlotIdx::new(r.input),
            mirror::SlotIdx::new(r.output),
            mirror::WorkflowDigest::from_bytes(r.abi),
        );
        assert_eq!(actual_outcome(a), expected, "production {r:?}");
        assert_eq!(mirror_outcome(b), expected, "mirror {r:?}");
    }

    fn authorize(&mut self, timer: &RetryTimerV1, expected: Outcome) {
        let a = self
            .rust
            .authorize_retry(timer)
            .map(|()| actual::ActionReplayEffect::Apply);
        let b = self
            .model
            .authorize_retry(timer)
            .map(|()| mirror::ActionReplayEffect::Apply);
        assert_eq!(actual_outcome(a), expected);
        assert_eq!(mirror_outcome(b), expected);
    }

    fn pending(&mut self, r: Request) {
        let t = r.ticket;
        let m = r.mirrored();
        self.schedule(r, Outcome::Apply);
        assert_eq!(
            self.rust
                .require_failed_attempt_matches_schedule(t.action, t.step, 1),
            Ok(())
        );
        assert_eq!(
            self.model
                .require_failed_attempt_matches_schedule(m.action, m.step, 1),
            Ok(())
        );
        let mismatch = r.divergence("action failure attempt does not match schedule ticket");
        let a = self
            .rust
            .require_failed_attempt_matches_schedule(t.action, t.step, 2);
        let b = self
            .model
            .require_failed_attempt_matches_schedule(m.action, m.step, 2);
        assert_eq!(
            actual_outcome(a.map(|()| actual::ActionReplayEffect::Apply)),
            mismatch
        );
        assert_eq!(
            mirror_outcome(b.map(|()| mirror::ActionReplayEffect::Apply)),
            mismatch
        );
        self.rust.mark_failed(t.action, t.step);
        self.model.mark_failed(m.action, m.step);
        let mut wrong = r.timer();
        wrong.failed_ticket.fencing_token = 2;
        self.authorize(&wrong, r.divergence("invalid durable retry authority"));
        self.schedule(r.retry(), Outcome::Blocked(t.action.get(), t.step.get()));
        self.authorize(&r.timer(), Outcome::Apply);
        self.complete(r, 7, Outcome::Blocked(t.action.get(), t.step.get()));
        self.check(r, true, false);
        self.authorize(&r.timer(), r.divergence("invalid durable retry authority"));
    }

    fn complete(&mut self, r: Request, digest: u8, expected: Outcome) {
        self.envelope(r, digest, 1, (Taint::Clean, mirror::Taint::Clean), expected);
    }

    fn envelope(
        &mut self,
        r: Request,
        digest: u8,
        len: u32,
        taint: (Taint, mirror::Taint),
        expected: Outcome,
    ) {
        let output = SlotIdx::new(r.output);
        let abi = WorkflowDigest::from_bytes(r.abi);
        let mirrored = r.mirrored();
        let slot = mirror::SlotIdx::new(r.output);
        let hash = mirror::WorkflowDigest::from_bytes(r.abi);
        let a = self
            .rust
            .require_scheduled_ticket(r.ticket, output, abi)
            .and_then(|()| {
                self.rust.mark_completed_envelope_effect(
                    r.ticket,
                    output,
                    len,
                    taint.0,
                    [digest; 32],
                    abi,
                )
            });
        let b = self
            .model
            .require_scheduled_ticket(mirrored, slot, hash)
            .and_then(|()| {
                self.model.mark_completed_envelope_effect(
                    mirrored,
                    slot,
                    len,
                    taint.1,
                    [digest; 32],
                    hash,
                )
            });
        assert_eq!(actual_outcome(a), expected);
        assert_eq!(mirror_outcome(b), expected);
    }

    fn check(&self, r: Request, failed: bool, completed: bool) {
        let t = r.ticket;
        let m = r.mirrored();
        assert_eq!(self.rust.has_failed(t.action, t.step), failed);
        assert_eq!(self.model.has_failed(m.action, m.step), failed);
        assert_eq!(self.rust.has_completed(t.action, t.step), completed);
        assert_eq!(self.model.has_completed(m.action, m.step), completed);
        assert_eq!(
            self.rust.scheduled_slots(t.action, t.step),
            Some((SlotIdx::new(r.input), SlotIdx::new(r.output)))
        );
        assert_eq!(
            self.rust.require_scheduled_ticket(
                t,
                SlotIdx::new(r.output),
                WorkflowDigest::from_bytes(r.abi)
            ),
            Ok(())
        );
        assert_eq!(
            self.model.require_scheduled_ticket(
                m,
                mirror::SlotIdx::new(r.output),
                mirror::WorkflowDigest::from_bytes(r.abi)
            ),
            Ok(())
        );
        assert_eq!(
            self.model.retry_attempts.get(&(m.action, m.step)).copied(),
            failed.then_some(2)
        );
    }
}

#[test]
fn retry_masks_preserve_independent_authority() {
    let primary = Request::new(1, 1);
    for mut peer in [Request::new(1, 2), Request::new(2, 1)] {
        peer.input = 2;
        let mut base = Pair::default();
        base.pending(primary);
        base.pending(peer);
        for mask in 0..512 {
            for rekey in [false, true] {
                for peer_first in [false, true] {
                    let mut pair = base.clone();
                    if mask != 0 {
                        pair.schedule(
                            primary.retry().changed(mask, rekey),
                            primary.divergence("invalid durable retry authority"),
                        );
                    }
                    pair.check(primary, true, false);
                    pair.check(peer, true, false);
                    let (first, second) = if peer_first {
                        (peer, primary)
                    } else {
                        (primary, peer)
                    };
                    pair.schedule(first.retry(), Outcome::Apply);
                    pair.schedule(first.retry(), Outcome::Duplicate);
                    pair.check(first.retry(), false, false);
                    pair.check(second, true, false);
                    pair.schedule(second.retry(), Outcome::Apply);
                    for action in [second, first] {
                        pair.complete(
                            action,
                            7,
                            action.divergence(
                                "action completion envelope does not match schedule ticket",
                            ),
                        );
                        pair.complete(action.retry(), 7, Outcome::Apply);
                        pair.complete(
                            action.retry(),
                            8,
                            action.divergence("divergent action completion envelope"),
                        );
                        pair.complete(action.retry(), 7, Outcome::Duplicate);
                        pair.check(action.retry(), false, true);
                    }
                    pair.check(second.retry(), false, true);
                }
            }
        }
    }
}

#[test]
fn completion_taint_is_part_of_duplicate_identity() {
    let variants = [
        (Taint::Clean, mirror::Taint::Clean),
        (Taint::DerivedFromSecret, mirror::Taint::DerivedFromSecret),
        (Taint::Secret, mirror::Taint::Secret),
        (Taint::Random, mirror::Taint::Random),
        (Taint::TimeDependent, mirror::Taint::TimeDependent),
    ];
    let r = Request::new(1, 1);
    for original in variants {
        let mut pair = Pair::default();
        pair.schedule(r, Outcome::Apply);
        pair.envelope(r, 7, 1, original, Outcome::Apply);
        pair.envelope(
            r,
            7,
            2,
            original,
            r.divergence("divergent action completion envelope"),
        );
        for other in variants {
            let expected = if original.0 == other.0 {
                Outcome::Duplicate
            } else {
                r.divergence("divergent action completion envelope")
            };
            pair.envelope(r, 7, 1, other, expected);
            pair.envelope(r, 7, 1, original, Outcome::Duplicate);
            pair.check(r, false, true);
        }
    }
}

#[test]
fn exhausted_retry_cannot_reopen_the_failed_ticket() {
    let first = Request::new(1, 1);
    let last = first.retry();
    let mut pair = Pair::default();
    pair.pending(first);
    pair.schedule(last, Outcome::Apply);
    let t = last.ticket;
    let m = last.mirrored();
    pair.rust.mark_failed(t.action, t.step);
    pair.model.mark_failed(m.action, m.step);
    let mut exhausted = last.timer();
    exhausted.next_attempt = 3;
    pair.authorize(
        &exhausted,
        last.divergence("invalid durable retry authority"),
    );
    pair.schedule(last, Outcome::Blocked(t.action.get(), t.step.get()));
    let mut over = last;
    over.ticket.attempt = exhausted.next_attempt;
    pair.schedule(over, Outcome::Blocked(t.action.get(), t.step.get()));
    assert_eq!(pair.model.retry_attempts.get(&(m.action, m.step)), None);
    assert!(pair.rust.has_failed(t.action, t.step));
    assert!(pair.model.has_failed(m.action, m.step));
}

#[test]
fn separate_runs_cannot_spend_each_others_retry() {
    // Replay owns one tracker per run. Both trackers have the same action and step.
    let left = Request::new(1, 1);
    let right = left.changed(256, true);
    let mut a = Pair::default();
    let mut b = Pair::default();
    a.pending(left);
    b.pending(right);
    a.schedule(
        right.retry(),
        left.divergence("invalid durable retry authority"),
    );
    b.schedule(
        left.retry(),
        right.divergence("invalid durable retry authority"),
    );
    a.check(left, true, false);
    b.check(right, true, false);
    a.schedule(left.retry(), Outcome::Apply);
    b.check(right, true, false);
    b.schedule(right.retry(), Outcome::Apply);
    b.complete(right.retry(), 7, Outcome::Apply);
    a.check(left.retry(), false, false);
    a.complete(left.retry(), 7, Outcome::Apply);
    b.check(right.retry(), false, true);
    a.check(left.retry(), false, true);
}

#[test]
fn schedule_guard_rejects_individual_completion_changes() {
    let first = Request::new(1, 1);
    let valid = first.retry();
    let mut stale_fence = valid;
    stale_fence.ticket.fencing_token = first.ticket.fencing_token;
    let mut pair = Pair::default();
    pair.pending(first);
    pair.schedule(valid, Outcome::Apply);
    for altered in [
        stale_fence,
        valid.changed(64, false),
        valid.changed(128, false),
    ] {
        let expected =
            valid.divergence("action completion envelope does not match schedule ticket");
        let a = pair.rust.require_scheduled_ticket(
            altered.ticket,
            SlotIdx::new(altered.output),
            WorkflowDigest::from_bytes(altered.abi),
        );
        let b = pair.model.require_scheduled_ticket(
            altered.mirrored(),
            mirror::SlotIdx::new(altered.output),
            mirror::WorkflowDigest::from_bytes(altered.abi),
        );
        assert_eq!(
            actual_outcome(a.map(|()| actual::ActionReplayEffect::Apply)),
            expected,
            "{altered:?}"
        );
        assert_eq!(
            mirror_outcome(b.map(|()| mirror::ActionReplayEffect::Apply)),
            expected,
            "{altered:?}"
        );
        pair.check(valid, false, false);
    }
    pair.complete(valid, 7, Outcome::Apply);
    pair.complete(valid, 7, Outcome::Duplicate);
}
