use super::{Taint, validate_label};
use crate::value::join_taint;

// Contract order, deliberately independent of the enum's wire discriminants.
fn label(position: u8) -> Taint {
    match position {
        0 => Taint::Clean,
        1 => Taint::Random,
        2 => Taint::TimeDependent,
        3 => Taint::DerivedFromSecret,
        _ => Taint::Secret,
    }
}

// One inductive step: `prior` summarizes the labels already encountered.
// Adding one nested label must never repair an insufficient outer claim.
#[kani::proof]
#[kani::unwind(48)]
fn adding_nested_label() {
    let claim = kani::any::<u8>() % 5;
    let prior = kani::any::<u8>() % 5;
    let added = kani::any::<u8>() % 5;
    let supplied = label(claim);
    let before = validate_label(supplied, label(prior)).is_ok();
    let nested = validate_label(supplied, label(added)).is_ok();
    let joined = join_taint(label(prior), label(added));
    let after = validate_label(supplied, joined).is_ok();
    kani::assert(before == (claim >= prior), "prior label is a minimum");
    kani::assert(nested == (claim >= added), "nested label is a minimum");
    kani::assert(
        joined == label(prior.max(added)),
        "join keeps stronger label",
    );
    kani::assert(
        after == (before && nested),
        "checking both equals checking the join",
    );
    kani::cover!(
        claim == 0 && prior == 0 && added == 4 && before && !after,
        "nested secret blocks clean claim"
    );
    kani::cover!(
        claim == 4 && prior == 0 && added == 4 && after,
        "secret claim covers mixed contents"
    );
    kani::cover!(
        claim == 2 && prior == 3 && added == 0 && !after,
        "clean addition cannot erase secrecy"
    );
}
