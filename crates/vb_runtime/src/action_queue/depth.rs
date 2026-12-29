#![forbid(unsafe_code)]

#[cfg_attr(flux, flux_rs::sig(fn(used: usize, capacity: usize) -> bool[used >= capacity]))]
pub(super) const fn full(used: usize, capacity: usize) -> bool {
    used >= capacity
}

#[cfg_attr(flux, flux_rs::sig(fn(used: usize, capacity: usize) -> usize{n: (used >= capacity && n == 0) || (used < capacity && n == capacity - used)}))]
pub(super) const fn remaining(used: usize, capacity: usize) -> usize {
    match capacity.checked_sub(used) {
        Some(left) => left,
        None => 0,
    }
}
