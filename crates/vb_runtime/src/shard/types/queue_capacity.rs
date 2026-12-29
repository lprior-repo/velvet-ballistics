//! Decisions on one observation of the migration-aware queue length.

pub(super) const fn remaining(capacity: usize, len: usize) -> usize {
    capacity.saturating_sub(len)
}

pub(super) const fn full(capacity: usize, len: usize) -> bool {
    len == capacity
}

#[cfg(kani)]
#[kani::proof]
fn command_queue_remaining_capacity() {
    let capacity: usize = kani::any();
    let len: usize = kani::any();
    let free = remaining(capacity, len);
    if len < capacity {
        assert!(free > 0);
        assert_eq!(len.checked_add(free), Some(capacity));
    } else {
        assert_eq!(free, 0);
    }
}

#[cfg(kani)]
#[kani::proof]
fn command_queue_is_full() {
    let capacity: usize = kani::any();
    let len: usize = kani::any();
    // Saturation above capacity must not turn equality into a threshold.
    assert_eq!(full(capacity, len), capacity.checked_sub(len) == Some(0));
}
