#![forbid(unsafe_code)]
#[cfg(flux)]
extern crate flux_core;
#[path = "../../crates/vb_runtime/src/shard/timer_table.rs"]
mod timer_table;

#[cfg(test)]
mod boundary {
    use super::timer_table::{may_set, places};

    #[test]
    fn allocation_is_paired_and_overflow_safe() {
        for len in [0, 1, 9, usize::MAX - 1, usize::MAX] {
            assert_eq!(places(Some(3), Some(7), len), Some((3, 7, len)));
            assert_eq!(places(None, Some(7), len), None);
            assert_eq!(places(Some(3), None, len), None);
            assert_eq!(
                places(None, None, len),
                len.checked_add(1).map(|n| (len, len, n))
            );
        }
    }

    #[test]
    fn admitted_insert_fits_both_limits_and_replacement_never_grows() {
        let edges = [0, 1, 2, usize::MAX - 1, usize::MAX];
        for len in edges {
            for capacity in edges {
                for slots in edges {
                    assert!(may_set(true, len, capacity, slots));
                    assert_eq!(
                        super::admitted_update(3, 7, len, capacity, slots),
                        Some((3, 7, len))
                    );
                    assert_eq!(
                        super::admitted_insert(len, capacity, slots),
                        places(None, None, len).filter(|(_, _, next)| *next <= capacity.min(slots))
                    );
                    let fits = places(None, None, len)
                        .is_some_and(|(_, _, next)| next <= capacity.min(slots));
                    assert_eq!(may_set(false, len, capacity, slots), fits);
                }
            }
        }
    }
}

// Compose both actual kernels. No precondition on len, even at usize::MAX.
#[cfg_attr(flux, flux_rs::sig(fn(len: usize, capacity: usize, slots: usize)
    -> Option<(usize[len], usize[len], usize{n: n == len + 1 && n <= capacity && n <= slots})>
        [len < capacity && len < slots]))]
fn admitted_insert(len: usize, capacity: usize, slots: usize) -> Option<(usize, usize, usize)> {
    if timer_table::may_set(false, len, capacity, slots) {
        timer_table::places(None, None, len)
    } else {
        None
    }
}

#[cfg_attr(flux, flux_rs::sig(fn(entry: usize, step: usize, len: usize, capacity: usize, slots: usize)
    -> Option<(usize[entry], usize[step], usize[len])>[true]))]
fn admitted_update(
    entry: usize,
    step: usize,
    len: usize,
    capacity: usize,
    slots: usize,
) -> Option<(usize, usize, usize)> {
    if timer_table::may_set(true, len, capacity, slots) {
        timer_table::places(Some(entry), Some(step), len)
    } else {
        None
    }
}
