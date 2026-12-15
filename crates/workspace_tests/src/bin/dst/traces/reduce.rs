use super::{Error, Op, Outcome, Reduction, Writer, replay};
pub(crate) fn minimize(ops: &[Op], writer: Writer, budget: usize) -> Result<Reduction, Error> {
    reduce(ops, budget, |candidate| replay(candidate, writer))
}

pub(super) fn reduce(
    ops: &[Op],
    budget: usize,
    mut run: impl FnMut(&[Op]) -> Result<Outcome, Error>,
) -> Result<Reduction, Error> {
    if !(2..=4096).contains(&budget) {
        return Err(Error::Budget);
    }
    let original = run(ops)?;
    let failure = original.failure.ok_or(Error::NoFailure)?;
    if run(ops)? != original {
        return Err(Error::Unstable);
    }
    // Replay stops at first divergence, so both initial runs exercised exactly this prefix.
    let mut best = Reduction {
        ops: ops.get(..original.steps).ok_or(Error::Size)?.to_vec(),
        attempts: 2,
        failure,
    };
    let mut width = (best.ops.len() >> 1).max(1);
    while width > 0 {
        let mut start = 0usize;
        while start.saturating_add(width) <= best.ops.len() {
            if best.attempts.saturating_add(2) > budget {
                return Ok(best);
            }
            let mut trial = best.ops.clone();
            trial.drain(start..start.saturating_add(width));
            best.attempts = best.attempts.saturating_add(1);
            // Deletion may remove a prerequisite or the entire trace. A backend
            // error means the candidate was never tested and must reach the caller.
            let observed = match run(&trial) {
                Ok(outcome) => Some(outcome),
                Err(Error::Prerequisite) => None,
                Err(Error::Size) if trial.is_empty() => None,
                Err(error) => return Err(error),
            };
            if let Some(observed) = observed.filter(|outcome| outcome.failure == Some(failure)) {
                best.attempts = best.attempts.saturating_add(1);
                if run(&trial)? == observed {
                    trial.truncate(observed.steps);
                    best.ops = trial;
                    start = 0;
                    continue;
                }
            }
            start = start.saturating_add(1);
        }
        width >>= 1;
    }
    Ok(best)
}
