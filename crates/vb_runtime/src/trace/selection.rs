#![forbid(unsafe_code)]

pub(crate) const fn should_drain(owner: u64, target: u64, drained: usize, limit: usize) -> bool {
    owner == target && drained < limit
}

#[cfg(kani)]
#[kani::proof]
fn verify_trace_drain_selection() {
    let target: u64 = kani::any();
    let owner: u64 = kani::any();
    let drained: usize = kani::any();
    let limit: usize = kani::any();
    let selected = should_drain(owner, target, drained, limit);
    if owner != target || drained >= limit {
        assert!(!selected);
    } else {
        assert!(selected);
    }
    kani::cover!(owner != target && drained < limit, "skip peer with room");
    kani::cover!(owner == target && drained == limit, "budget exhausted");
    kani::cover!(
        selected && drained.checked_add(1) == Some(limit),
        "last slot"
    );
}
