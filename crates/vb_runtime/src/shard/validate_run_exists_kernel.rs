#![forbid(unsafe_code)]

/// Preserve the run table membership decision for the typed error adapter.
pub(crate) const fn validate_run_exists(run_present: bool) -> bool {
    run_present
}
