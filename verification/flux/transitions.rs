#![forbid(unsafe_code)]

// Load Flux's bundled checked integer contracts.
#[cfg(flux)]
extern crate flux_core;

#[path = "../../crates/vb_runtime/src/recovery/full/boundary_range.rs"]
mod boundary_range;
#[path = "../../crates/vb_runtime/src/shard/checkpoint_due.rs"]
mod checkpoint_due;
#[path = "../../crates/vb_runtime/src/action_queue/depth.rs"]
mod depth;
#[path = "../../crates/vb_runtime/src/shard/history_room.rs"]
mod history_room;
#[path = "../../crates/vb_runtime/src/recovery/full/pending/pending_authority.rs"]
mod pending_authority;
#[path = "../../crates/vb_core/src/action/retry.rs"]
mod retry;
#[cfg(test)]
#[macro_use]
#[path = "../../crates/vb_storage/src/test_assertions.rs"]
mod test_assertions;

// The standalone transition tests have no runtime. Supply the mathematical
// limits from TickRowBudget.cfg, independently of the kernels under test.
#[cfg(test)]
fn tick_room_observations() -> test_assertions::TestResult<Vec<(usize, usize)>> {
    let rooms = (0_usize..=19).map(|room| {
        let limit = room.saturating_sub(4).min(14);
        (limit, limit / 6)
    });
    Ok(rooms.collect())
}

#[path = "../../crates/vb_runtime/src/engine/drive/tick_rows.rs"]
mod tick_rows;
#[path = "../../crates/vb_runtime/src/shard/timer_table.rs"]
mod timer_table;

#[path = "../../crates/vb_runtime/src/runtime/checkpoint_startup/choice.rs"]
mod startup_choice;
#[path = "../../crates/vb_runtime/src/runtime/checkpoint_startup/fit.rs"]
mod startup_fit;

#[cfg(test)]
mod startup_cases;

#[cfg(test)]
mod boundary_cases;

#[cfg(test)]
mod tests {
    use super::{boundary_range, depth, history_room, pending_authority, tick_rows, timer_table};

    #[test]
    fn pending_range_keeps_prior_refusals_and_includes_endpoints() {
        let edges = [0, 1, u64::MAX - 1, u64::MAX];
        for first in edges {
            for last in edges {
                for prior in [false, true] {
                    assert_eq!(boundary_range::blocked(prior, None, first, last), prior);
                    for seq in edges {
                        assert_eq!(
                            boundary_range::blocked(prior, Some(seq), first, last),
                            prior || !(first..=last).contains(&seq)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn restore_requires_one_owner_and_an_issued_attempt() {
        for expected in [0, u64::MAX] {
            for row in [0, u64::MAX] {
                for ticket in [0, u64::MAX] {
                    check_attempts(expected, row, ticket);
                }
            }
        }
    }

    fn check_attempts(expected: u64, row: u64, ticket: u64) {
        let bounds = [0, 1, 2, u16::MAX];
        for run_attempt in bounds {
            for attempt in bounds {
                for capacity in bounds {
                    let accepted = pending_authority::permits(
                        expected,
                        row,
                        ticket,
                        run_attempt,
                        attempt,
                        capacity,
                    );
                    assert_eq!(
                        accepted,
                        expected == ticket
                            && expected == row
                            && run_attempt > 0
                            && (1..=capacity).contains(&attempt)
                    );
                }
            }
        }
    }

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
