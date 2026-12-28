#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= items && out <= lanes && (out == items || out == lanes),
))]
#[cfg_attr(flux, flux_rs::sig(fn(items: u32, lanes: u32) -> u32{v: v <= items && v <= lanes && (v == items || v == lanes)}))]
pub(super) const fn effective(items: u32, lanes: u32) -> u32 {
    if items < lanes { items } else { lanes }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out >= prior && out >= child && (out == prior || out == child),
))]
#[cfg_attr(flux, flux_rs::sig(fn(prior: u16, child: u16) -> u16{v: v >= prior && v >= child && (v == prior || v == child)}))]
pub(super) const fn peak(prior: u16, child: u16) -> u16 {
    if child > prior { child } else { prior }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (seen == nested),
))]
#[cfg_attr(flux, flux_rs::sig(fn(seen: bool, nested: bool) -> bool[seen == nested]))]
pub(super) const fn accounted(seen: bool, nested: bool) -> bool {
    seen == nested
}

/// Preserve overflow separately from a total outside the final u16 range.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if acc + extra <= u64::MAX { Some((acc + extra) as u64) } else { None }),
))]
pub(super) const fn accumulate(acc: u64, extra: u64) -> Option<u64> {
    acc.checked_add(extra)
}
