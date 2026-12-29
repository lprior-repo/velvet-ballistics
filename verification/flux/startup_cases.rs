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
