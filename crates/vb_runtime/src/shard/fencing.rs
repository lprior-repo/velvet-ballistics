#![forbid(unsafe_code)]

use std::collections::HashMap;

use vb_core::RunId;

pub(crate) type FencingToken = u64;

#[derive(Debug, Default)]
pub(crate) struct FencingTokens {
    current: HashMap<RunId, FencingToken>,
    next: FencingToken,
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
    }

    pub(crate) fn prepare_mint(&mut self, run: RunId) -> crate::RuntimeResult<FencingToken> {
        let token = super::fencing_kernel::next_fence(self.next).ok_or(
            crate::RuntimeError::UnsupportedOperation {
                operation: "action_fencing_exhausted",
            },
        )?;
        if !self.current.contains_key(&run) {
            self.current
                .try_reserve(1)
                .map_err(|_| crate::RuntimeError::from(vb_storage::JournalError::QueueFull))?;
        }
        Ok(token)
    }

    pub(crate) fn restore(&mut self, run: RunId, token: FencingToken) {
        if token == 0 {
            return;
        }
        self.next = super::fencing_kernel::restored_counter(self.next, token);
        self.current.insert(run, token);
    }

    pub(crate) fn accepts(&self, run: RunId, token: FencingToken) -> bool {
        if token == 0 {
            return true;
        }
        self.current
            .get(&run)
            .is_none_or(|current| *current == token)
    }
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
