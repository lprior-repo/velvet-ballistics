#[path = "../../crates/vb_runtime/src/recovery/input_binding/recovery_input_scope.rs"]
mod recovery_input_scope;

use vstd::prelude::*;

verus! {

/// The selected admission and slot must both be authoritative. The marker
/// is opaque: the statement holds for every taint, including Secret.
fn retained<T: Copy>(sole: bool, budget: Option<(bool, bool)>, owner: u64, run: u64,
                     declarations: &[Option<T>], slot: usize) -> (out: Option<T>)
    ensures
        out.is_some() == (sole && budget == Some((true, true)) && owner == run
            && slot < declarations@.len() && declarations@[slot as int].is_some()),
        out.is_some() ==> out == declarations@[slot as int],
{
    let row = if sole && recovery_input_scope::bound(budget) { Some((owner, ())) } else { None };
    match recovery_input_scope::current(row, run) {
        Ok(()) => recovery_input_scope::marker(declarations, slot),
        Err(_) => None,
    }
}

} // verus!
