//! Replays the paths TLC printed as `op,op,...|observation` rows.

use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Model<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

/// Walks every path that is not the start of a longer one from a fresh system.
/// `step` applies one operation and says what production then shows. The model has
/// to print that observation for the same path; where it leaves the engine a
/// choice it prints several. Returns the number of paths walked, or every
/// disagreement.
pub(crate) fn replay<S>(
    rows: &str,
    start: impl Fn() -> Check<S>,
    step: impl Fn(S, &str) -> Check<(S, String)>,
) -> Check<usize> {
    let mut model = Model::new();
    for row in rows.lines() {
        let (path, seen) = row.split_once('|').ok_or("row without observation")?;
        model.entry(path).or_default().insert(seen);
    }
    let mut paths = model.keys().copied().peekable();
    let mut walked = 0usize;
    let mut wrong = BTreeSet::new();
    while let Some(path) = paths.next() {
        // A comma sorts before every other character used, so a longer path that
        // starts with this one comes next.
        let longer = paths.peek().and_then(|next| next.strip_prefix(path));
        if longer.is_some_and(|rest| rest.starts_with(',')) {
            continue;
        }
        if let Err(error) = walk(path, &model, start()?, &step) {
            wrong.insert(error.to_string());
        }
        walked = walked.checked_add(1).ok_or("path count overflow")?;
    }
    if wrong.is_empty() {
        return Ok(walked);
    }
    let wrong = Vec::from_iter(wrong).join("\n");
    Err(format!("engine and model disagree:\n{wrong}").into())
}

fn walk<S>(
    path: &str,
    model: &Model<'_>,
    mut state: S,
    step: &impl Fn(S, &str) -> Check<(S, String)>,
) -> Check {
    let mut done = String::new();
    for op in path.split(',') {
        if !done.is_empty() {
            done.push(',');
        }
        done.push_str(op);
        let (next, seen) = step(state, op).map_err(|error| format!("{done}: {error}"))?;
        state = next;
        let allowed = model.get(done.as_str()).ok_or("path without a row")?;
        if !allowed.contains(seen.as_str()) {
            return Err(format!("{done}: engine {seen}, model {allowed:?}").into());
        }
    }
    Ok(())
}
