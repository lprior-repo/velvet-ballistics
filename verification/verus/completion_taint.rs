#[path = "../../crates/vb_core/src/value/taint.rs"]
mod taint;

use taint::Taint;
use vstd::prelude::*;

verus! {

spec fn from_secret(t: Taint) -> bool {
    t == Taint::Secret || t == Taint::DerivedFromSecret
}

/// A label covers a requirement exactly when joining the two changes nothing,
/// which is how the rule is stated for the lattice.
fn covering_is_joining(required: Taint, supplied: Taint) -> (out: bool)
    ensures out,
{
    let covers = taint::covers_taint(required, supplied);
    let joined = taint::join_taint(required, supplied);
    covers == matches_label(joined, supplied)
}

fn matches_label(a: Taint, b: Taint) -> (out: bool)
    ensures out == (a == b),
{
    taint::covers_taint(a, b) && taint::covers_taint(b, a)
}

/// A value that goes from action to action. Each worker labels its result, and
/// a result is taken only when its label covers the label of the input. Once a
/// secret went in, no chain of accepted results brings out a value that is
/// called free of it.
fn pass_on(input: Taint, labels: &[Taint]) -> (out: Option<Taint>)
    ensures out matches Some(last) ==> (from_secret(input) ==> from_secret(last))
        && (input == Taint::Secret ==> last == Taint::Secret),
{
    let mut now = input;
    let mut i: usize = 0;
    while i < labels.len()
        invariant
            i <= labels@.len(),
            from_secret(input) ==> from_secret(now),
            input == Taint::Secret ==> now == Taint::Secret,
        decreases labels@.len() - i,
    {
        if !taint::covers_taint(now, labels[i]) {
            return None;
        }
        now = labels[i];
        i += 1;
    }
    Some(now)
}

}
