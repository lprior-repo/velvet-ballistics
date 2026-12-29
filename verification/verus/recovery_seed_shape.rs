#[path = "../../crates/vb_runtime/src/recovery/frame/seed_shape.rs"]
mod seed_shape;

use vstd::prelude::*;

verus! {

/// The first step, PC, step rows and pending actions share one extent. Slots do not.
fn seed_extents(steps: usize, slots: usize, first: usize, pc: usize,
                step_rows: usize, slot_rows: usize, pending: usize) -> (ok: bool)
    ensures ok <==> (first < steps && pc < steps && step_rows <= steps
        && pending <= steps && slot_rows <= slots),
{
    seed_shape::dimensions(steps, first, pc)
        && seed_shape::within_caps(steps, slots, step_rows, slot_rows, pending)
}

/// For each pair examined, both keys are legal and map to distinct cells.
/// The traversal and typed key projections are pinned Rust, not proved here.
fn distinct_cells(left: usize, right: usize, extent: usize) -> (ok: bool)
    ensures
        ok <==> (left < extent && right < extent && left != right),
        ok ==> extent >= 2,
        ok ==> left + 1 <= extent && right + 1 <= extent,
{
    seed_shape::in_range(left, extent) && seed_shape::in_range(right, extent)
        && !seed_shape::same_key(left, right)
}

}
