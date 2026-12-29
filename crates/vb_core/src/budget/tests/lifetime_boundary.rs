use super::lifetime_kernel::{Deadline, deadline};

#[test]
fn last_whole_second_leaves_exactly_615_millis_for_the_start() {
    const LAST_SECONDS: u64 = 18_446_744_073_709_551;
    const LIMIT: u64 = 18_446_744_073_709_551_000;
    assert_eq!(
        deadline(615, LAST_SECONDS),
        Deadline::At {
            limit_millis: LIMIT,
            deadline: u64::MAX,
        }
    );
    assert_eq!(deadline(616, LAST_SECONDS), Deadline::TooLate(LIMIT));
    assert_eq!(deadline(0, 18_446_744_073_709_552), Deadline::LimitTooLarge);
}
