#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// An enforced failure that does not fit the journal byte budget is refused
/// before any checkpoint is built.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (enforced && over_budget),
))]
pub(crate) const fn budget_refuses(enforced: bool, over_budget: bool) -> bool {
    enforced && over_budget
}

/// A failure batch commits only when the budget allows it and its checkpoint encoded.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (!budget_refused && encoded),
))]
pub(crate) const fn checkpoint_commits(budget_refused: bool, encoded: bool) -> bool {
    !budget_refused && encoded
}

#[cfg(test)]
mod tests {
    use super::{budget_refuses, checkpoint_commits};

    #[test]
    fn budget_refusal_is_enforced_and_over_budget_only() {
        assert!(budget_refuses(true, true));
        assert!(!budget_refuses(false, true));
        assert!(!budget_refuses(true, false));
    }

    #[test]
    fn checkpoint_commits_only_when_budget_allows_and_it_encoded() {
        assert!(checkpoint_commits(false, true));
        assert!(!checkpoint_commits(false, false));
        assert!(!checkpoint_commits(true, true));
    }
}
