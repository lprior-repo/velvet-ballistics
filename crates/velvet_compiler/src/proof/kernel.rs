//! D2 affine consequence checker. The caller supplies authenticated premises
//! and binds every column to the same variable across the entire judgment.

const MAX_VARIABLES: usize = 64;
const MAX_ROWS: usize = 256;
type Checked<T> = Result<T, &'static str>;

/// Verify a nonnegative linear combination of affine inequalities.
///
/// A row lists the constant first, followed by one coefficient per variable.
/// Each row denotes a value greater than or equal to zero. The witness uses
/// strictly increasing, zero-based premise indices and positive weights.
/// Omitted rows have weight zero. The scale must be positive.
///
/// The scaled goal minus the weighted premises must be a nonnegative constant.
/// This rule proves an implication only. It does not establish the premises,
/// their joint satisfiability or the safety of any machine arithmetic.
///
/// # Errors
/// Rejects malformed or oversized rows, an invalid witness, arithmetic
/// overflow or a residual that fails to establish the requested implication.
pub(super) fn proves(
    goal: &[i64],
    premises: &[Vec<i64>],
    scale: u32,
    weights: &[(u32, u32)],
) -> Result<(), &'static str> {
    shape(goal, premises, scale, weights)?;
    let mut buffer = [0_i128; MAX_VARIABLES + 1];
    let residual = buffer.get_mut(..goal.len()).ok_or("E_LIMIT")?;
    for (slot, value) in residual.iter_mut().zip(goal) {
        *slot = scaled(*value, scale)?;
    }
    subtract(residual, premises, weights)?;
    let (constant, variables) = residual.split_first().ok_or("E_EVIDENCE")?;
    if !super::policy::accepts(true, *constant)
        || variables.iter().any(|c| !super::policy::accepts(false, *c))
    {
        return Err("E_UNPROVED");
    }
    Ok(())
}

fn shape(goal: &[i64], premises: &[Vec<i64>], scale: u32, weights: &[(u32, u32)]) -> Checked<()> {
    if goal.len() > MAX_VARIABLES + 1 || premises.len() > MAX_ROWS || weights.len() > MAX_ROWS {
        return Err("E_LIMIT");
    }
    if goal.is_empty() || scale == 0 || weights.len() > premises.len() {
        return Err("E_EVIDENCE");
    }
    if premises.iter().any(|row| row.len() != goal.len()) {
        return Err("E_EVIDENCE");
    }
    Ok(())
}

fn subtract(residual: &mut [i128], premises: &[Vec<i64>], weights: &[(u32, u32)]) -> Checked<()> {
    let mut previous = None;
    for &(index, weight) in weights {
        if weight == 0 || previous.is_some_and(|last| index <= last) {
            return Err("E_EVIDENCE");
        }
        let position = usize::try_from(index).map_err(|_| "E_EVIDENCE")?;
        let row = premises.get(position).ok_or("E_EVIDENCE")?;
        for (slot, coefficient) in residual.iter_mut().zip(row) {
            let term = scaled(*coefficient, weight)?;
            *slot = super::policy::subtract(*slot, term).ok_or("E_OVERFLOW")?;
        }
        previous = Some(index);
    }
    Ok(())
}

fn scaled(value: i64, factor: u32) -> Checked<i128> {
    super::policy::scale(i128::from(value), i128::from(factor)).ok_or("E_OVERFLOW")
}
