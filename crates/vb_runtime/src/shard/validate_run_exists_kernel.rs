#![forbid(unsafe_code)]

/// Preserve the run table membership decision for the typed error adapter.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == run_present,
))]
pub(crate) const fn validate_run_exists(run_present: bool) -> bool {
    run_present
}
