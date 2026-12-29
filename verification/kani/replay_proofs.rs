#[path = "../../crates/kani_support/src/lib.rs"]
mod fixed;
#[path = "../../crates/vb_storage/src/recovery/types/replay/resolution.rs"]
mod resolution;

use resolution::{Outcome, record, resolved};
use std::collections::HashSet;

#[kani::proof]
#[kani::unwind(17)]
fn completed_resolves() {
    let key: (u16, u16) = kani::any();
    let mut completed = HashSet::with_hasher(fixed::fixed_random_state());
    let mut failed = HashSet::with_hasher(fixed::fixed_random_state());
    record(&mut completed, &mut failed, key, Outcome::Completed);
    assert!(resolved(&completed, &failed, &key));
    assert!(failed.is_empty());
}

#[kani::proof]
#[kani::unwind(17)]
fn failed_resolves() {
    let key: (u16, u16) = kani::any();
    let mut completed = HashSet::with_hasher(fixed::fixed_random_state());
    let mut failed = HashSet::with_hasher(fixed::fixed_random_state());
    record(&mut completed, &mut failed, key, Outcome::Failed);
    assert!(resolved(&completed, &failed, &key));
    assert!(completed.is_empty());
}
