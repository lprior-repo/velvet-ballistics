#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The sizes that a finished action's output must stay within.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) absolute: u32,
    pub(crate) contract: u32,
    pub(crate) blob: u64,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fit {
    Fits,
    /// The worker names another length than the output has.
    Misreported,
    AboveAbsolute,
    AboveContract,
    AboveBlob,
}

/// Whether an output may be stored: its named length is the real one and every
/// limit holds. A refusal names a limit that is really broken.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is Fits <==> (declared == actual && actual <= limits.absolute
        && actual <= limits.contract && actual <= limits.blob),
    out is Misreported <==> declared != actual,
    out is AboveAbsolute ==> actual > limits.absolute,
    out is AboveContract ==> actual > limits.contract && actual <= limits.absolute,
    out is AboveBlob ==> actual > limits.blob && actual <= limits.contract && actual <= limits.absolute,
))]
pub(crate) fn judge(declared: u32, actual: u32, limits: Limits) -> Fit {
    if declared != actual {
        Fit::Misreported
    } else if actual > limits.absolute {
        Fit::AboveAbsolute
    } else if actual > limits.contract {
        Fit::AboveContract
    } else if u64::from(actual) > limits.blob {
        Fit::AboveBlob
    } else {
        Fit::Fits
    }
}
