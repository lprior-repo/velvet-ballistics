#![forbid(unsafe_code)]

/// Prefer the legacy gate record while retaining the bound registry fallback.
pub(crate) const fn open_gate_for(legacy: Option<u64>, bound: Option<u64>) -> Option<u64> {
    match legacy {
        Some(id) => Some(id),
        None => bound,
    }
}
