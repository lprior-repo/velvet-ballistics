#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a gate is bound to, compared with the run that it is used for.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Compared {
    pub(crate) same_artifact: bool,
    pub(crate) bound_attempt: u16,
    pub(crate) run_attempt: u16,
    pub(crate) same_policy: bool,
    pub(crate) same_input: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Artifact,
    Attempt,
    Policy,
    Input,
}

/// The first part in which the gate and the run differ. Without one the gate
/// was made for this attempt of this run under this plan, policy and input.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is None <==> (compared.same_artifact && compared.bound_attempt == compared.run_attempt
        && compared.same_policy && compared.same_input),
    out == Some(Part::Artifact) <==> !compared.same_artifact,
    out == Some(Part::Attempt) ==> compared.bound_attempt != compared.run_attempt,
    out == Some(Part::Policy) ==> !compared.same_policy,
    out == Some(Part::Input) ==> !compared.same_input,
))]
pub(crate) const fn first_difference(compared: Compared) -> Option<Part> {
    if !compared.same_artifact {
        Some(Part::Artifact)
    } else if compared.bound_attempt != compared.run_attempt {
        Some(Part::Attempt)
    } else if !compared.same_policy {
        Some(Part::Policy)
    } else if !compared.same_input {
        Some(Part::Input)
    } else {
        None
    }
}
