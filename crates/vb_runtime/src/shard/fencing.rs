#![forbid(unsafe_code)]

use std::collections::HashMap;

use super::issued::{self, Call, Issued};
use vb_core::RunId;
use vb_core::action::ActionTicket;

pub(crate) type FencingToken = u64;

#[derive(Debug, Default)]
pub(crate) struct FencingTokens {
    current: HashMap<RunId, FencingToken>,
    next: FencingToken,
    failed: HashMap<RunId, ActionTicket>,
    issued: HashMap<RunId, Issued>,
}

impl FencingTokens {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn mint(&mut self, run: RunId) -> FencingToken {
        self.next = self.next.saturating_add(1);
        let token = self.next;
        self.current.insert(run, token);
        token
    }

    pub(crate) fn remove(&mut self, run: RunId) {
        self.current.remove(&run);
        self.failed.remove(&run);
        self.issued.remove(&run);
    }

    pub(crate) fn prepare_mint(&mut self, run: RunId) -> crate::RuntimeResult<FencingToken> {
        let token = super::fencing_kernel::next_fence(self.next).ok_or(
            crate::RuntimeError::UnsupportedOperation {
                operation: "action_fencing_exhausted",
            },
        )?;
        reserve(&mut self.current, run)?;
        reserve(&mut self.issued, run)?;
        Ok(token)
    }

    pub(crate) fn restore(&mut self, run: RunId, token: FencingToken) {
        if token == 0 {
            return;
        }
        self.next = super::fencing_kernel::restored_counter(self.next, token);
        self.current.insert(run, token);
    }

    pub(crate) fn issued_with(&self, ticket: &ActionTicket) -> Issued {
        issued::after(
            self.issued.get(&ticket.run).copied().unwrap_or_default(),
            call(ticket),
        )
    }

    /// Whether a ticket goes on with the call that the run issued last.
    pub(crate) fn goes_on(&self, ticket: &ActionTicket) -> bool {
        issued::goes_on(
            self.issued.get(&ticket.run).copied().unwrap_or_default(),
            call(ticket),
        )
    }

    pub(crate) fn count_issue(&mut self, ticket: &ActionTicket) {
        self.issued.insert(ticket.run, self.issued_with(ticket));
    }

    pub(crate) fn restore_issued(&mut self, run: RunId, issued: Issued) {
        self.issued.insert(run, issued);
    }

    pub(crate) fn reserve_failed(&mut self, run: RunId) -> crate::RuntimeResult<()> {
        reserve(&mut self.failed, run)
    }

    /// Remembers the failed attempt of a call that will be retried.
    pub(crate) fn remember_failed(&mut self, ticket: ActionTicket) -> crate::RuntimeResult<()> {
        reserve(&mut self.failed, ticket.run)?;
        self.failed.insert(ticket.run, ticket);
        Ok(())
    }

    /// A retry carries the key of the attempt that failed, also when that attempt was
    /// issued by a release that made keys in another way.
    pub(crate) fn retried_key(&self, next: &ActionTicket) -> u128 {
        self.failed
            .get(&next.run)
            .filter(|failed| {
                failed.step == next.step
                    && failed.seq == next.seq
                    && failed.action == next.action
                    && failed.run_attempt == next.run_attempt
            })
            .map_or(next.idempotency_key, |failed| failed.idempotency_key)
    }

    pub(crate) fn accepts(&self, run: RunId, token: FencingToken) -> bool {
        super::fencing_kernel::may_act(self.current.get(&run).copied(), token)
    }
}

/// Room for the entry of `run`, so that writing it after the append cannot fail.
fn reserve<T>(entries: &mut HashMap<RunId, T>, run: RunId) -> crate::RuntimeResult<()> {
    if entries.contains_key(&run) {
        return Ok(());
    }
    entries
        .try_reserve(1)
        .map_err(|_| crate::RuntimeError::from(vb_storage::JournalError::QueueFull))
}

fn call(ticket: &ActionTicket) -> Call {
    Call {
        run_attempt: ticket.run_attempt,
        step: ticket.step.get(),
        seq: ticket.seq.get(),
        attempt: ticket.attempt,
    }
}

/// The count of a run that goes on from its journal.
pub(crate) fn issued_in(events: &[vb_storage::JournalEvent]) -> Issued {
    events
        .iter()
        .fold(Issued::default(), |so_far, event| match event {
            vb_storage::JournalEvent::ActionScheduledTicket { ticket, .. } => {
                issued::after(so_far, call(ticket))
            }
            _ => so_far,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: RunId = RunId::new(7);

    #[test]
    fn minted_tokens_increase_and_the_latest_is_accepted() {
        let mut tokens = FencingTokens::new();
        let first = tokens.mint(RUN);
        assert!(tokens.accepts(RUN, first));
        let second = tokens.mint(RUN);
        assert!(second > first);
        assert!(tokens.accepts(RUN, second));
        assert!(!tokens.accepts(RUN, first), "superseded token accepted");
    }

    #[test]
    fn zero_token_is_always_accepted() {
        let mut tokens = FencingTokens::new();
        let minted = tokens.mint(RUN);
        assert!(tokens.accepts(RUN, 0));
        assert!(tokens.accepts(RunId::new(99), 0));
        assert!(!tokens.accepts(RUN, minted.saturating_add(1)));
    }

    #[test]
    fn unknown_run_is_accepted_after_recovery() {
        let tokens = FencingTokens::new();
        assert!(tokens.accepts(RunId::new(1234), 42));
    }

    #[test]
    fn restore_keeps_the_journaled_token_authoritative() {
        let mut tokens = FencingTokens::new();
        tokens.restore(RUN, 40);
        assert!(tokens.accepts(RUN, 40));
        assert!(!tokens.accepts(RUN, 39));
        let next = tokens.mint(RUN);
        assert!(next > 40, "mint must not reuse a restored token");
    }

    #[test]
    fn a_ticket_goes_on_with_the_last_call_only() {
        let ticket = |step, seq, run_attempt, attempt| ActionTicket {
            run: RUN,
            step: vb_core::StepIdx::new(step),
            seq: vb_core::SeqNo::new(seq),
            action: vb_core::ActionId::new(0),
            run_attempt,
            attempt,
            idempotency_key: 0,
            capacity: 2,
            fencing_token: 0,
        };
        let mut tokens = FencingTokens::new();
        assert!(tokens.goes_on(&ticket(1, 4, 1, 1)), "nothing is known yet");
        tokens.count_issue(&ticket(1, 4, 1, 2));
        assert!(tokens.goes_on(&ticket(1, 4, 1, 1)), "a retry");
        assert!(
            tokens.goes_on(&ticket(1, 4, 2, 1)),
            "an operator starts it again"
        );
        assert!(!tokens.goes_on(&ticket(1, 5, 1, 1)), "the next pass");
        assert!(!tokens.goes_on(&ticket(2, 4, 1, 1)), "its handler");
    }

    #[test]
    fn restore_ignores_zero() {
        let mut tokens = FencingTokens::new();
        let minted = tokens.mint(RUN);
        tokens.restore(RUN, 0);
        assert!(tokens.accepts(RUN, minted));
    }

    #[test]
    fn prepared_token_keeps_old_authority_until_publication()
    -> proptest::test_runner::TestCaseResult {
        let mut tokens = FencingTokens::new();
        let old = tokens.mint(RUN);
        let staged = tokens.prepare_mint(RUN)?;
        proptest::prop_assert_eq!(Some(staged), old.checked_add(1));
        proptest::prop_assert!(tokens.accepts(RUN, old));
        proptest::prop_assert!(!tokens.accepts(RUN, staged));
        proptest::prop_assert_eq!(tokens.next, old);
        tokens.restore(RUN, staged);
        proptest::prop_assert!(!tokens.accepts(RUN, old));
        proptest::prop_assert!(tokens.accepts(RUN, staged));
        Ok(())
    }

    #[test]
    fn a_prepared_ticket_has_room_for_all_that_follows_its_row()
    -> proptest::test_runner::TestCaseResult {
        let mut tokens = FencingTokens::new();
        tokens.prepare_mint(RUN)?;
        proptest::prop_assert!(tokens.current.capacity() > 0);
        proptest::prop_assert!(tokens.issued.capacity() > 0);
        proptest::prop_assert!(tokens.current.is_empty() && tokens.issued.is_empty());
        tokens.reserve_failed(RUN)?;
        proptest::prop_assert!(tokens.failed.capacity() > 0 && tokens.failed.is_empty());
        Ok(())
    }

    #[test]
    fn prepared_token_refuses_exhaustion_without_saturation() {
        let mut tokens = FencingTokens::new();
        tokens.restore(RUN, u64::MAX);
        assert_eq!(
            tokens.prepare_mint(RUN),
            Err(crate::RuntimeError::UnsupportedOperation {
                operation: "action_fencing_exhausted",
            })
        );
        assert!(tokens.accepts(RUN, u64::MAX));
        assert_eq!(tokens.next, u64::MAX);
    }

    #[test]
    fn next_fence_follows_the_journaled_highest() {
        assert_eq!(super::super::fencing_kernel::next_fence(2), Some(3));
        assert_eq!(super::super::fencing_kernel::next_fence(u64::MAX), None);
    }

    #[test]
    fn remove_clears_run_entry_without_rewinding_counter() {
        let mut tokens = FencingTokens::new();
        let first = tokens.mint(RUN);
        assert!(tokens.current.contains_key(&RUN));
        tokens.remove(RUN);
        assert!(!tokens.current.contains_key(&RUN));
        let second = tokens.mint(RunId::new(8));
        assert!(second > first, "removing a run must not rewind next");
    }
}
