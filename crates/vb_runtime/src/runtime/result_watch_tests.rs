use super::Watch;
use vb_core::ids::RunId;

const RUN: RunId = RunId::new(7);
const OTHER: RunId = RunId::new(8);

#[test]
fn a_result_waits_for_the_run_that_was_named() {
    let mut watch = Watch::Idle;
    assert!(watch.begin(RUN));
    assert!(!watch.begin(OTHER), "a shard keeps one result");
    watch.settle(OTHER, || 1);
    assert_eq!(watch.take(RUN), None);
    watch.settle(RUN, || 2);
    watch.settle(RUN, || 3);
    watch.abandon(RUN);
    assert!(!watch.begin(OTHER), "an uncollected result is not replaced");
    assert_eq!(watch.take(OTHER), None);
    assert_eq!(watch.take(RUN), Some(2));
    assert_eq!(watch.take(RUN), None);
    assert!(watch.begin(OTHER));
}

#[test]
fn a_run_without_a_result_frees_the_watch() {
    let mut watch = Watch::<u8>::Idle;
    assert!(watch.begin(RUN));
    watch.abandon(OTHER);
    assert_eq!(watch, Watch::Waiting(RUN));
    watch.abandon(RUN);
    assert_eq!(watch, Watch::Idle);
}
