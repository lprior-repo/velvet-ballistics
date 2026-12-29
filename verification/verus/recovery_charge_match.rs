#[path = "../../crates/vb_runtime/src/recovery/full/frame_counters/recovery_charge_match.rs"]
mod recovery_charge_match;

use vstd::prelude::*;

verus! {
// For fixed journal counters, no two distinct checkpoint triples can match.
fn unique_match(journal: (u64, u16, u16), a: (u64, u16, u16), b: (u64, u16, u16)) -> (both: bool)
    ensures both == (a == journal && b == a),
{
    recovery_charge_match::same_charge(journal.0, journal.1, journal.2, a.0, a.1, a.2)
        && recovery_charge_match::same_charge(journal.0, journal.1, journal.2, b.0, b.1, b.2)
}

// A handler in the outer group but outside the inner one releases only the inner group.
fn nested_exit(lo: u16, hi: u16, start: u16, join: u16, failed: u16, handler: u16) -> (inner_only: bool)
    requires lo <= start, join <= hi, start < failed <= join,
    ensures inner_only == (lo < handler <= start || join < handler <= hi),
{
    recovery_charge_match::exits_group(start, join, failed, handler)
        && !recovery_charge_match::exits_group(lo, hi, failed, handler)
}
}
