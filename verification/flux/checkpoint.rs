#![forbid(unsafe_code)]

#[path = "../../crates/vb_runtime/src/run_checkpoint/image_identity.rs"]
mod image_identity;
#[path = "../../crates/vb_runtime/src/run_checkpoint/retry_guard.rs"]
mod retry_guard;

#[cfg(test)]
mod tests {
    use super::image_identity::{Identity, classify};
    use super::retry_guard::{Position, position};

    #[test]
    fn retry_checks_pending_owner_before_frame_count() {
        for pending in [false, true] {
            for pc in [0, u16::MAX] {
                for retry in [0, u16::MAX] {
                    for attempts in [0, 1, usize::MAX] {
                        let verdict = match (pending && pc == retry, attempts == 1) {
                            (false, _) => Position::WrongStep,
                            (true, false) => Position::WrongCount,
                            (true, true) => Position::CheckAdmission,
                        };
                        assert_eq!(position(pending, pc, retry, attempts, 1), verdict);
                    }
                }
            }
        }
    }

    #[test]
    fn dimensions_do_not_wrap_to_the_plan() {
        let edges = [0, 1, 65_535, 65_536, 65_537, usize::MAX];
        for steps in edges {
            for slots in edges {
                for count in [0, 1, u16::MAX] {
                    let frame = (steps, slots);
                    let plan = (usize::from(count), 1);
                    let exact = u16::try_from(steps) == Ok(count) && u16::try_from(slots) == Ok(1);
                    let want = if exact {
                        Identity::Matches
                    } else {
                        Identity::Dimensions
                    };
                    assert_eq!(classify(3, true, true, true, frame, plan), want);
                }
            }
        }
    }

    #[test]
    fn earlier_identity_errors_take_precedence() {
        for (version, workflow, artifact, run, error) in [
            (2, false, false, false, Identity::Version),
            (3, false, false, false, Identity::Workflow),
            (3, true, false, false, Identity::Artifact),
            (3, true, true, false, Identity::Run),
        ] {
            assert_eq!(
                classify(version, workflow, artifact, run, (1, 2), (3, 4)),
                error
            );
        }
    }
}
