#[path = "../../crates/vb_core/src/manual_gate/record_binding.rs"]
mod record_binding;

use vstd::prelude::*;

verus! {

pub fn compare(record: bool, binding: bool, risk: bool, separation: bool) -> (checks: (bool, bool))
    ensures checks.1 ==> checks.0,
        checks.0 ==> (checks.1 == (risk && separation)),
{
    (record_binding::paired(record, binding), record_binding::extend(record, binding, risk, separation))
}

pub fn no_repair(gate: bool, run: bool, action: bool, evidence: bool, prompt: bool, escalation: bool) -> (ok: bool)
    ensures ok == (gate && run && action && evidence && prompt && escalation),
{
    let base = record_binding::same_gate(gate, run, action, evidence, prompt, escalation);
    record_binding::extend(base, true, true, true)
}

} // verus!
