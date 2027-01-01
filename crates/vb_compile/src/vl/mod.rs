#![deny(clippy::pedantic)]
#![forbid(
    unsafe_code,
    unused_must_use,
    unconditional_recursion,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]
//! Experimental pure QA profile. The host fixes the schema and contract.
use vb_core::{
    EngineSignal, StepBudget, ValueStore,
    ids::RunId,
    new_run_frame, run_until_blocked,
    value::{SlotValue, Taint},
    workflow::CompiledWorkflow,
};

type Check<T> = Result<T, String>;
const NAMES: [&str; 4] = ["clean", "owner", "review", "tests"];
mod batch;
pub use batch::{Batch, compile_batch};
#[cfg(test)]
mod batch_tests;
mod fold;
pub use fold::{Fold, FoldValue, compile_fold};
#[cfg(test)]
mod fold_tests;
mod kernel;
pub use kernel::{Fault, Gate};
mod lower;
use lower::lower;
mod surface;
/// Maximum encoded source length for the qa1 profile.
pub const SOURCE_BYTES: usize = 1024;

// Four distinct inputs allow at most six pairwise incomparable clauses.
const MAX_CLAUSES: usize = 6;
type Clauses = arrayvec::ArrayVec<u8, MAX_CLAUSES>;

fn clause(text: &str) -> Check<u8> {
    let mut mask = 0;
    let mut last = None;
    for (position, name) in text.split('|').enumerate() {
        if position >= NAMES.len() {
            return Err("E_WIDTH".into());
        }
        let i = NAMES
            .iter()
            .position(|s| *s == name)
            .ok_or_else(|| format!("E_NAME {name:?}"))?;
        if last.is_some_and(|n| n >= i) {
            return Err("E_ORDER sort distinct alternatives".into());
        }
        mask |= 1 << i;
        last = Some(i);
    }
    Ok(mask)
}

fn parse(text: &str) -> Check<Clauses> {
    if text.len() > 160 || !text.is_ascii() {
        return Err("E_SOURCE".into());
    }
    let body = text.strip_prefix("qa1 ").ok_or("E_PROFILE")?;
    let mut clauses = Clauses::new();
    let mut last = None;
    for word in body.split(' ') {
        let mask = clause(word)?;
        if last.is_some_and(|s| s >= word) {
            return Err("E_ORDER sort distinct clauses".into());
        }
        if clauses
            .iter()
            .any(|&other| other & mask == other || other & mask == mask)
        {
            return Err("E_REDUNDANT remove implied clause".into());
        }
        clauses.try_push(mask).map_err(|_| "E_CLAUSES")?;
        last = Some(word);
    }
    Ok(clauses)
}

fn expression(clauses: &[u8]) -> String {
    // Reconstruct exclusively from host names, never interpolate agent source.
    let parts = clauses
        .iter()
        .map(|mask| {
            let terms = NAMES
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, name)| format!("$input.{name}"))
                .collect::<Vec<_>>();
            format!("({})", terms.join(" or "))
        })
        .collect::<Vec<_>>();
    parts.join(" and ")
}

fn evaluate(plan: &CompiledWorkflow, bits: u8) -> Check<bool> {
    if bits >= kernel::ROWS {
        return Err("E_ROW".into());
    }
    if plan.node_count() != 2 {
        return Err("E_NODES".into());
    }
    let mut frame = new_run_frame(RunId::new(1), plan).map_err(|e| format!("{e:?}"))?;
    if plan.input_slots().len() != NAMES.len() {
        return Err("E_SCHEMA".into());
    }
    for (i, slot) in plan.input_slots().iter().enumerate() {
        frame
            .write_slot(slot.slot, SlotValue::Bool(bits & (1 << i) != 0))
            .map_err(|e| format!("{e:?}"))?;
    }
    match run_until_blocked(plan, &mut frame, StepBudget::new(2), &mut ValueStore::new()) {
        Ok(EngineSignal::Finished(SlotValue::Bool(v), Taint::Clean)) if frame.executed() == 2 => {
            Ok(v)
        }
        other => Err(format!("E_RUNTIME {other:?}")),
    }
}

fn contract(bits: u8, allow: bool) -> Check<()> {
    let clean = bits & 1 != 0;
    let owner = bits & 2 != 0;
    let review = bits & 4 != 0;
    let tests = bits & 8 != 0;
    let witness = format!("clean={clean} owner={owner} review={review} tests={tests}");
    if allow && !(clean && tests && (owner || review)) {
        return Err(format!("E_UNSAFE {witness} got=true"));
    }
    if !allow && clean && tests && review {
        return Err(format!("E_BLOCKED {witness} got=false"));
    }
    Ok(())
}

/// Compile a Velvet .vl decision under the fixed qa1 host policy.
///
/// # Errors
/// Rejects malformed, over-budget, unsafe or inconsistent programs.
pub fn compile(source: &[u8]) -> Result<Gate, String> {
    if source.len() > SOURCE_BYTES {
        return Err("E_SIZE".into());
    }
    let text = std::str::from_utf8(source).map_err(|_| "E_UTF8")?;
    let clauses = surface::read(text)?;
    let mut table = 0;
    for row in 0..kernel::ROWS {
        let value = clauses.iter().all(|mask| mask & row != 0);
        contract(row, value)?;
        if value {
            table |= 1 << row;
        }
    }
    let gate = Gate::admit(table).map_err(|_| "E_POLICY")?;
    let plan = lower(&clauses)?;
    for row in 0..kernel::ROWS {
        if evaluate(&plan, row)? != gate.decide(row).map_err(|_| "E_ROW")? {
            return Err(format!("E_LOWER row={row}"));
        }
    }
    Ok(gate)
}

#[cfg(test)]
mod tests;
