use super::{Keep, on_release};

#[test]
fn idle_refusal_precedes_eviction_and_includes_excess() {
    assert_eq!(on_release(1, 1, 1, 1, 1), Keep::Drop);
    assert_eq!(on_release(256, 255, 0, 0, 255), Keep::Drop);
}

#[test]
fn maximum_byte_limit_still_requires_room_on_overflow() {
    let half = 1_u64 << 63;
    assert_eq!(on_release(0, 1, half, half - 1, u64::MAX), Keep::Store);
    assert_eq!(on_release(0, 1, half, half, u64::MAX), Keep::MakeRoom);
}
