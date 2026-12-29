#![forbid(unsafe_code)]

#[path = "../../crates/vb_runtime/src/action_queue/depth.rs"]
mod depth;
#[path = "../../crates/vb_runtime/src/shard/timer_table.rs"]
mod timer_table;

#[cfg(test)]
mod tests {
    use super::{depth, timer_table};

    #[test]
    fn admission_checks_both_limits_unless_replacing() {
        for used in [0, 1, usize::MAX - 1, usize::MAX] {
            for capacity in [0, 1, usize::MAX] {
                for places in [0, 1, usize::MAX] {
                    assert!(timer_table::may_set(true, used, capacity, places));
                    assert_eq!(
                        timer_table::may_set(false, used, capacity, places),
                        used < capacity.min(places)
                    );
                }
            }
        }
    }

    #[test]
    fn depth_at_or_above_capacity_has_no_room() {
        for used in [0, 1, 65_535, 65_536, usize::MAX] {
            for capacity in [0, 1, 65_536, usize::MAX] {
                assert_eq!(depth::full(used, capacity), used >= capacity);
                assert_eq!(
                    depth::remaining(used, capacity),
                    capacity.saturating_sub(used)
                );
            }
        }
    }
}
