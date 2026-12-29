#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Evidence {
    NotRequired,
    WrongAttestation,
    CheckCompatibility,
}

/// Keep the fallible compatibility check behind the attestation check.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is NotRequired <==> (!strict && !journaled),
    out is WrongAttestation <==> ((strict || journaled) && !attested),
    out is CheckCompatibility <==> ((strict || journaled) && attested),
))]
pub(crate) fn evidence(strict: bool, journaled: bool, attested: bool) -> Evidence {
    if !strict && !journaled {
        Evidence::NotRequired
    } else if !attested {
        Evidence::WrongAttestation
    } else {
        Evidence::CheckCompatibility
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> (stage is NotRequired || (stage is CheckCompatibility && same_decision)),
))]
pub(crate) fn accepts(stage: Evidence, same_decision: bool) -> bool {
    match stage {
        Evidence::NotRequired => true,
        Evidence::WrongAttestation => false,
        Evidence::CheckCompatibility => same_decision,
    }
}
