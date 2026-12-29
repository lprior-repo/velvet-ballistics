#![forbid(unsafe_code)]

// Load Flux's bundled checked integer contracts.
#[cfg(flux)]
extern crate flux_core;

#[path = "../../crates/vb_runtime/src/action_queue/depth.rs"]
mod depth;
#[path = "../../crates/vb_runtime/src/shard/history_room.rs"]
mod history_room;
#[path = "../../crates/vb_runtime/src/engine/drive/tick_rows.rs"]
mod tick_rows;
#[path = "../../crates/vb_runtime/src/shard/timer_table.rs"]
mod timer_table;

#[cfg(test)]
mod tests {
    use super::{depth, history_room, tick_rows, timer_table};

    #[test]
    fn serving_preserves_the_ending_even_at_counter_exhaustion() {
        let edges = [0, 1, 4, 16, 20, u64::MAX - 4, u64::MAX - 1, u64::MAX];
        for held in edges {
            for serving in edges {
                for ending in edges {
                    let needed = u128::from(held) + u128::from(serving) + u128::from(ending);
                    for limit in edges {
                        assert_eq!(
                            history_room::may_serve(held, serving, ending, limit),
                            needed <= u128::from(limit)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn tick_cap_reserves_trailer_before_admitting_units() {
        let edges = [0, 1, 4, 6, 10, usize::MAX - 1, usize::MAX];
        for limit in edges {
            for width in edges {
                assert_eq!(
                    tick_rows::units_within(limit, width),
                    limit.checked_div(width).unwrap_or(0)
                );
                for used in edges {
                    assert_eq!(
                        tick_rows::may_start_step(used, limit, width),
                        used as u128 + width as u128 <= limit as u128
                    );
                    assert_eq!(
                        tick_rows::tick_row_limit(limit, used, width),
                        limit.min(used.saturating_sub(width))
                    );
                }
            }
        }
    }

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
