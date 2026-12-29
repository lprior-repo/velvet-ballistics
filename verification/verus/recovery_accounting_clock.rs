#[path = "../../crates/vb_runtime/src/recovery/accounting/recovery_accounting_clock.rs"]
mod recovery_accounting_clock;

use vstd::prelude::*;

verus! {
// The terminal gate does not enforce live admission requirements. When it
// requests deadline validation, both paths must use the exact same start.
fn origin_contract<T>(origin: Option<u64>, budget: Option<T>)
    -> (out: (Result<Option<u64>, ()>, Option<(u64, T)>))
    ensures
        out.0.is_err() == (budget.is_some() && origin.is_none()),
        out.0.is_ok() ==> out.0 == Ok::<Option<u64>, ()>(origin),
        out.1.is_none() == (origin.is_none() || budget.is_none()),
        out.1 matches Some((time, limit)) ==> out.0 == Ok::<Option<u64>, ()>(Some(time)) && budget == Some(limit),
{
    let live = recovery_accounting_clock::resolve(origin, budget.is_some());
    (live, recovery_accounting_clock::terminal(origin, budget))
}
}
