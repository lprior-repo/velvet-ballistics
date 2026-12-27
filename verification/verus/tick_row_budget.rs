#[path = "../../crates/vb_runtime/src/engine/drive/tick_rows.rs"]
mod tick_rows;

use vstd::prelude::*;

verus! {

/// The gate admits a unit exactly when its worst case fits in the room left by the rows already written.
pub fn gate_admits_exactly_when_worst_case_fits(rows_used: usize, limit: usize, worst_case: usize) -> (out: bool)
    ensures
        out == (rows_used + worst_case <= limit),
{
    tick_rows::may_start_step(rows_used, limit, worst_case)
}

/// The unit budget never allows more units than fit in the limit at the worst case per unit.
pub fn units_budget_fits_limit(limit: usize, worst_case: usize) -> (units: usize)
    requires
        worst_case > 0,
    ensures
        units == limit / worst_case,
        units * worst_case <= limit,
{
    let units = tick_rows::units_within(limit, worst_case);
    assert(units == limit / worst_case);
    assert(units * worst_case <= limit) by (nonlinear_arith)
        requires units == limit / worst_case, worst_case > 0;
    units
}

/// Model of one tick: each admitted unit adds at most `worst` rows (ROWS_PER_UNIT in production).
/// The loop never writes past the limit, and the admitted units never exceed the unit budget.
pub fn tick_never_writes_past_limit(limit: usize, worst: usize, steps: usize) -> (rows: usize)
    requires
        worst > 0,
    ensures
        rows <= limit,
{
    let budget = tick_rows::units_within(limit, worst);
    let mut rows: usize = 0;
    let mut units: usize = 0;
    let mut taken: usize = 0;
    while taken < steps
        invariant
            rows <= limit,
            units <= budget,
            taken <= steps,
        decreases steps - taken,
    {
        if !tick_rows::may_start_step(rows, limit, worst) || units >= budget {
            break;
        }
        rows = rows + worst;
        units = units + 1;
        taken = taken + 1;
    }
    rows
}

/// Whatever the units write, the trailer rows of the same batch still fit in the journal.
pub fn trailer_rows_always_fit(capacity: usize, room: usize, trailer: usize, rows: usize) -> (limit: usize)
    ensures
        limit <= capacity,
        0 < rows <= limit ==> rows + trailer <= room,
{
    tick_rows::tick_row_limit(capacity, room, trailer)
}

}
