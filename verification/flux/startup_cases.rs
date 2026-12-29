use super::{startup_choice::use_image, startup_fit::fits};

#[test]
fn only_selected_images_in_authoritative_mode_replace_full_replay() {
    for enabled in [false, true] {
        for shadow in [false, true] {
            for selected in [false, true] {
                let mode = (enabled, shadow, selected);
                assert_eq!(
                    use_image(enabled, shadow, selected),
                    mode == (true, false, true)
                );
            }
        }
    }
}

#[test]
fn an_image_needs_matching_run_digest_and_three_full_width_sequences() {
    let edges = [0, 1, 1 << 32, (1 << 32) + 1, u64::MAX - 1, u64::MAX];
    for key in edges {
        for covered in edges {
            for journal_last in edges {
                let same_seq = (key, covered) == (covered, journal_last);
                for run in [false, true] {
                    for digest in [false, true] {
                        assert_eq!(
                            fits(run, key, covered, journal_last, digest),
                            (same_seq, run, digest) == (true, true, true)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn full_replay_requires_a_clean_refused_image_install() {
    for on in [false, true] {
        for selected in [false, true] {
            for refused in [false, true] {
                for clean in [false, true] {
                    let state = [on, selected, refused, clean];
                    assert_eq!(
                        super::startup_choice::retry_full(on, selected, refused, clean),
                        state == [true; 4]
                    );
                }
            }
        }
    }
}

#[test]
fn a_cut_follows_the_last_covered_row_without_overflow() {
    for index in [0, 1, usize::MAX - 1, usize::MAX] {
        for len in [0, 1, 2, usize::MAX] {
            let expected = index.checked_add(1).filter(|&after| after <= len);
            assert_eq!(super::startup_fit::boundary(index, len), expected);
        }
    }
}

#[test]
fn worker_progress_uses_wide_arithmetic_at_exhaustion() {
    use super::checkpoint_due::{due, end};
    let edges = [0, 1, 255, 256, 257, u64::MAX - 256, u64::MAX - 1, u64::MAX];
    for last in edges {
        for rows in edges {
            let stop = (u128::from(last) + 256).min(u128::from(rows));
            assert_eq!(u128::from(end(last, rows)), stop);
            for every in edges {
                let elapsed = u128::from(last) + u128::from(every) <= u128::from(rows);
                assert_eq!(due(rows, last, every, true), every != 0 && elapsed);
                assert!(!due(rows, last, every, false));
            }
        }
    }
}
