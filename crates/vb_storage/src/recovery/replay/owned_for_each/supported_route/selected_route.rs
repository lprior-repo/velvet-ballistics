#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (eligibility == Some(false)),
))]
pub(super) fn selected(eligibility: Option<bool>) -> bool {
    matches!(eligibility, Some(false))
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (attempt >= 2),
))]
pub(super) fn retry(attempt: u16) -> bool {
    attempt > 1
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (action && delay == Some(0u64)),
))]
pub(super) fn immediate(action: bool, delay: Option<u64>) -> bool {
    action && matches!(delay, Some(0))
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy)]
pub(super) enum Root {
    Scalar,
    Symbol(bool),
    Stored,
    Unknown,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(root == Root::Scalar || root == Root::Symbol(true)),
))]
pub(super) fn checkpoint(root: Root) -> bool {
    match root {
        Root::Scalar => false,
        Root::Symbol(resolved) => !resolved,
        Root::Stored | Root::Unknown => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_eligible_immediate_action_retry_selects_the_route() {
        for eligibility in [None, Some(false), Some(true)] {
            for attempt in [0, 1, 2, u16::MAX] {
                for action in [false, true] {
                    for delay in [None, Some(0), Some(1), Some(u64::MAX)] {
                        let actual =
                            selected(eligibility) && retry(attempt) && immediate(action, delay);
                        let expected = matches!(
                            (eligibility, attempt, action, delay),
                            (Some(false), 2.., true, Some(0))
                        );
                        assert_eq!(actual, expected);
                    }
                }
            }
        }
    }

    #[test]
    fn retained_roots_fail_closed_except_scalars_and_resolved_symbols() {
        assert!(!checkpoint(Root::Scalar));
        assert!(!checkpoint(Root::Symbol(true)));
        assert!(checkpoint(Root::Symbol(false)));
        assert!(checkpoint(Root::Stored));
        assert!(checkpoint(Root::Unknown));
    }
}
