#![forbid(unsafe_code)]

/// Prefer the legacy gate record while retaining the bound registry fallback.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if legacy.is_some() { legacy } else { bound }),
))]
pub(crate) const fn open_gate_for(legacy: Option<u64>, bound: Option<u64>) -> Option<u64> {
    match legacy {
        Some(id) => Some(id),
        None => bound,
    }
}
