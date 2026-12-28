#[path = "../../crates/vb_runtime/src/runtime/completion_observation/shown.rs"]
mod shown;
#[path = "../../crates/vb_core/src/value/taint.rs"]
mod taint;

use taint::Taint;
use shown::Shown;
use vstd::prelude::*;

verus! {

/// The label of a result is the join of everything that went into it. If one
/// of these came from a secret, no watcher ever sees the value.
fn watch(inputs: &[Taint], plain: bool) -> (out: Shown)
    ensures
        (exists|i: int| 0 <= i < inputs@.len() && taints_a_result(#[trigger] inputs@[i])) ==> !(out is Value),
{
    let mut label = Taint::Clean;
    let mut i: usize = 0;
    while i < inputs.len()
        invariant
            i <= inputs@.len(),
            (exists|k: int| 0 <= k < i && taints_a_result(#[trigger] inputs@[k])) ==> taints_a_result(label),
        decreases inputs@.len() - i,
    {
        label = taint::join_taint(label, inputs[i]);
        i += 1;
    }
    shown::of(Some(matches!(label, Taint::Clean)), plain)
}

spec fn taints_a_result(taint: Taint) -> bool {
    taint == Taint::Secret || taint == Taint::DerivedFromSecret
}

}
