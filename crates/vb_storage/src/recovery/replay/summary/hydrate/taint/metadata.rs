#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Extra<T> {
    Absent,
    Envelope(T),
    LegacyFrame,
    Corrupt,
}

// The decoder classifies bytes. This policy never guesses a corrupt envelope's taint.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    match extra {
        Extra::Absent => out == Some((fallback, false)),
        Extra::Envelope(t) => out == Some((t, false)),
        Extra::LegacyFrame => out == Some((fallback, true)),
        Extra::Corrupt => out.is_none(),
    },
))]
pub(super) fn resolve<T>(extra: Extra<T>, fallback: T) -> Option<(T, bool)> {
    match extra {
        Extra::Absent => Some((fallback, false)),
        Extra::Envelope(taint) => Some((taint, false)),
        Extra::LegacyFrame => Some((fallback, true)),
        Extra::Corrupt => None,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (prior || unsupported),
))]
pub(super) fn after_write(prior: bool, unsupported: bool) -> bool {
    prior || unsupported
}
