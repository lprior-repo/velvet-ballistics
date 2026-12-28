#[path = "../../crates/vb_runtime/src/action/dispatch_guard.rs"]
mod dispatch_guard;
use vstd::prelude::*;
verus! {

// A dirty input can neither reach a pure operation nor yield a clean output.
type Call = (u16, u32, bool, bool);
spec fn allowed(c: Call, id: u16, max: u32, dirty: bool) -> bool {
    c.0 == id && c.1 <= max && (dirty ==> !c.2 && !c.3)
}
spec fn dirty_before(calls: Seq<Call>, clean: bool, k: int) -> bool {
    if k == 0 { !clean } else { !calls[k - 1].3 }
}
fn chain(calls: &Vec<Call>, id: u16, max: u32, cap: u16, clean: bool) -> (n: u16)
    ensures n <= cap, n <= calls@.len(),
        n < cap && n < calls@.len() ==> !allowed(calls@[n as int], id, max, dirty_before(calls@, clean, n as int)),
        forall|k: int| 0 <= k < n ==> allowed(#[trigger] calls@[k], id, max, dirty_before(calls@, clean, k)),
        forall|k: int| 0 <= k < n ==> allowed(#[trigger] calls@[k], id, max, !clean),
{
    let mut n = 0u16;
    let mut input = clean;
    while (n as usize) < calls.len() && dispatch_guard::another(n, cap)
        invariant n <= cap, n <= calls@.len(), input ==> clean,
            !input == dirty_before(calls@, clean, n as int),
            forall|k: int| 0 <= k < n ==> allowed(#[trigger] calls@[k], id, max, dirty_before(calls@, clean, k)),
            forall|k: int| 0 <= k < n ==> allowed(#[trigger] calls@[k], id, max, !clean),
        decreases cap - n,
    {
        let (stored, size, pure, output) = calls[n as usize];
        if !dispatch_guard::identity(stored, id) || !dispatch_guard::input_fits(size, max)
            || !dispatch_guard::permits(pure, input) || !dispatch_guard::permits(output, input) { return n; }
        input = output;
        n += 1;
    }
    n
}

}
