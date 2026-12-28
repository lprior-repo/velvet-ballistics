#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Read {
    Direct(bool),
    Recovery,
    Admitted,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Verdict {
    WrongRun,
    Mismatch,
    Matched,
}

/// Direct reads have a source witness. Admitted reads intentionally report
/// identity mismatch (not WrongRun) and must next verify the admission.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is Matched) == (owner == run && artifact && mode != Read::Direct(false)),
    (out is WrongRun) == (owner != run && !(mode is Admitted)),
    (out is Mismatch) == (if owner != run { mode is Admitted }
        else { !artifact || mode == Read::Direct(false) }),
))]
pub(super) const fn retained(owner: u64, run: u64, artifact: bool, mode: Read) -> Verdict {
    if owner != run && !matches!(mode, Read::Admitted) {
        Verdict::WrongRun
    } else if owner != run || !artifact || matches!(mode, Read::Direct(false)) {
        Verdict::Mismatch
    } else {
        Verdict::Matched
    }
}
