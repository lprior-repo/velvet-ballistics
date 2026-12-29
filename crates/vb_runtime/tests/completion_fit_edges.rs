#[path = "../src/shard/helpers/completion_fit.rs"]
mod completion_fit;

use completion_fit::{Fit, Limits, judge};

#[test]
fn lifting_one_receipt_limit_exposes_the_next_refusal() {
    let actual = 4;
    let mut limits = Limits {
        absolute: 3,
        contract: 2,
        blob: 1,
    };
    assert_eq!(judge(3, actual, limits), Fit::Misreported);
    assert_eq!(judge(actual, actual, limits), Fit::AboveAbsolute);
    limits.absolute = actual;
    assert_eq!(judge(actual, actual, limits), Fit::AboveContract);
    limits.contract = actual;
    assert_eq!(judge(actual, actual, limits), Fit::AboveBlob);
    limits.blob = u64::from(actual);
    assert_eq!(judge(actual, actual, limits), Fit::Fits);
}

#[test]
fn widening_blob_limit_past_u32_does_not_reject_maximum_receipt() {
    let size = u32::MAX;
    let limits = Limits {
        absolute: size,
        contract: size,
        blob: u64::from(size) + 1,
    };
    assert_eq!(judge(size, size, limits), Fit::Fits);
}
