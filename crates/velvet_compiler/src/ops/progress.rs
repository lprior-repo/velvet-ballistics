//! An ordinal has three remaining transitions before admission, two while
//! pending and one while complete. Stuttering, unfair scheduling and host
//! failures are outside this local proof. The bound charges admission slots,
//! including slots later filtered out and both inputs of a binary stage.
use super::{mul, neg, sum};
use crate::{Check, Proof};

pub(super) fn queue(p: &mut Proof, n: i64) -> Check<()> {
    if n == 0 {
        return Ok(());
    }
    // Columns unlaunched, pending, ready. All represent distinct ordinals.
    let stock: &[&[i64]] = &[
        &[n, -1, -1, -1],
        &[0, 1, 0, 0],
        &[0, 0, 1, 0],
        &[0, 0, 0, 1],
    ];
    p.goal("queue.total", stock, &[mul(3, n)?, -3, -2, -1])?;
    p.goal("queue.nonnegative", stock, &[0, 3, 2, 1])?;
    step(p, "queue.reserve", [-1, 1, 0])?;
    step(p, "queue.complete", [0, -1, 1])?;
    step(p, "queue.retire", [0, 0, -1])
}

fn step(p: &mut Proof, label: &str, [du, dp, dr]: [i64; 3]) -> Check<()> {
    crate::need(crate::proof::policy::transition(du, dp, dr), "E_TRANSITION")?;
    let change = sum(&[mul(3, du)?, mul(2, dp)?, dr])?;
    // Last column is the rank after the step. The two final premises
    // encode new = 3*(u+du) + 2*(pending+dp) + (ready+dr).
    let rows: &[&[i64]] = &[
        &[du.min(0), 1, 0, 0, 0],
        &[dp.min(0), 0, 1, 0, 0],
        &[dr.min(0), 0, 0, 1, 0],
        &[change, 3, 2, 1, -1],
        &[neg(change)?, -3, -2, -1, 1],
    ];
    p.goal(label, rows, &[-1, 3, 2, 1, -1])?;
    p.goal("queue.next", rows, &[0, 0, 0, 0, 1])
}
