#![forbid(unsafe_code)]

pub(super) const MAX_POOL_CAPACITY: usize = 4_096;

pub(super) fn shard_capacity(max_active_runs: usize) -> usize {
    max_active_runs.min(MAX_POOL_CAPACITY)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Admission {
    BadCapacity,
    NoSteps,
    Ready,
}

pub(super) fn admit(steps: u16, capacity: usize) -> Admission {
    if capacity == 0 || capacity > MAX_POOL_CAPACITY {
        Admission::BadCapacity
    } else if steps == 0 {
        Admission::NoSteps
    } else {
        Admission::Ready
    }
}
