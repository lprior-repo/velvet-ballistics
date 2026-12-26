#![forbid(unsafe_code)]

#[cfg_attr(flux, flux_rs::sig(fn(requested: u16, limit: u16) -> bool[requested <= limit]))]
pub(super) const fn within_limit(requested: u16, limit: u16) -> bool {
    requested <= limit
}
