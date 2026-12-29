#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Missing {
    Budget,
    Input,
    Policy,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() == (budget && input && policy),
    (out == Err::<(), Missing>(Missing::Budget)) == !budget,
    (out == Err::<(), Missing>(Missing::Input)) == (budget && !input),
    (out == Err::<(), Missing>(Missing::Policy)) == (budget && input && !policy),
))]
pub(super) fn current(budget: bool, input: bool, policy: bool) -> Result<(), Missing> {
    if !budget {
        Err(Missing::Budget)
    } else if !input {
        Err(Missing::Input)
    } else if !policy {
        Err(Missing::Policy)
    } else {
        Ok(())
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum PolicyError {
    Missing,
    Mismatch,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_ok() == (comparison == Some(true)),
    (out == Err::<(), PolicyError>(PolicyError::Missing)) == comparison.is_none(),
    (out == Err::<(), PolicyError>(PolicyError::Mismatch)) == (comparison == Some(false)),
))]
pub(super) fn policy(comparison: Option<bool>) -> Result<(), PolicyError> {
    match comparison {
        None => Err(PolicyError::Missing),
        Some(false) => Err(PolicyError::Mismatch),
        Some(true) => Ok(()),
    }
}
