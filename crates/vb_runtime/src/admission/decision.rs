#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum DigestVerdict {
    Match,
    /// The stored artifact is not the one that the caller asked for.
    OtherArtifact,
    /// The stored proof was made for another artifact.
    OtherProof,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if !artifact_requested && !source_requested { DigestVerdict::OtherArtifact }
        else if !proof_names_artifact { DigestVerdict::OtherProof }
        else { DigestVerdict::Match }),
))]
pub(super) const fn digests(
    artifact_requested: bool,
    source_requested: bool,
    proof_names_artifact: bool,
) -> DigestVerdict {
    if !artifact_requested && !source_requested {
        DigestVerdict::OtherArtifact
    } else if !proof_names_artifact {
        DigestVerdict::OtherProof
    } else {
        DigestVerdict::Match
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (accepted_at >= required_at_least),
))]
#[cfg_attr(flux, flux_rs::sig(fn(accepted_at: u64, required: u64) -> bool[accepted_at >= required]))]
pub(super) const fn certificate_is_current(accepted_at: u64, required_at_least: u64) -> bool {
    accepted_at >= required_at_least
}

/// Every required capability was already found among the grants, so equal
/// counts mean that nothing beyond them was granted.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (required == granted),
))]
#[cfg_attr(flux, flux_rs::sig(fn(required: usize, granted: usize) -> bool[required == granted]))]
pub(super) const fn grants_nothing_extra(required: usize, granted: usize) -> bool {
    required == granted
}
