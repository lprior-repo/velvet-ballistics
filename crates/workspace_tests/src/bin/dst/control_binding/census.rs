use std::collections::BTreeSet;
use std::path::Path;

mod effect;
mod executed;
mod location_rows;
mod locations;
mod manifest;
mod scan;
#[cfg(test)]
mod tests;

pub(super) struct Binding {
    pub(super) source_id: String,
    pub(super) census_key: String,
    pub(super) model: String,
    pub(super) verification: String,
}

use executed::Executed;
pub(super) use location_rows::locations;
use manifest::{assign, mutators, parse, render, validate, verify};

const CENSUS: &str = include_str!("../census.tsv");
const REQUIRED: &str = include_str!("../required.txt");
const EXECUTED: &str = include_str!("../census_executed.tsv");

/// The functions that a model row and a replay really speak for: the row names
/// both, and the replay was measured to run the function. The rest of a bound
/// row is uncovered, and `counts` says how much that is.
pub(super) fn bindings(root: &Path) -> Result<Vec<Binding>, String> {
    let rows = parse(CENSUS)?;
    validate(root, &rows, REQUIRED)?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    verify(&rows, &assigned)?;
    let executed = Executed::parse(EXECUTED)?;
    executed.verify(&rows, &assigned)?;
    let bindings = rows
        .iter()
        .zip(assigned)
        .filter(|(row, _)| row.bound())
        .flat_map(|(row, functions)| {
            functions
                .into_iter()
                .filter(|function| executed.ran(&row.test, function))
                .map(|function| Binding {
                    source_id: function.to_owned(),
                    census_key: row.key.clone(),
                    model: row.tla.clone(),
                    verification: row.test.clone(),
                })
        })
        .collect();
    Ok(bindings)
}

/// The models that rows name whose replays nobody has measured yet.
pub(super) fn unmeasured_models() -> Result<BTreeSet<String>, String> {
    Ok(parse(CENSUS)?
        .into_iter()
        .filter(manifest::Row::is_unmeasured)
        .map(|row| row.tla)
        .collect())
}

/// How many state-changing functions have a replay that runs them, how many
/// have none or none that was measured, and how many are excluded with a reason.
pub(super) fn counts(root: &Path) -> Result<String, String> {
    let bound = bindings(root)?;
    let covered: BTreeSet<&str> = bound.iter().map(|b| b.source_id.as_str()).collect();
    let rows = parse(CENSUS)?;
    let ids = mutators(root)?;
    let excluded: usize = rows
        .iter()
        .zip(assign(&rows, &ids)?)
        .filter(|(row, _)| row.is_excluded())
        .map(|(_, functions)| functions.len())
        .sum();
    let unmeasured: usize = rows
        .iter()
        .zip(assign(&rows, &ids)?)
        .filter(|(row, _)| row.is_unmeasured())
        .map(|(_, functions)| functions.len())
        .sum();
    let uncovered = ids
        .len()
        .saturating_sub(covered.len())
        .saturating_sub(excluded);
    Ok(format!(
        "covered\t{}\nuncovered\t{uncovered}\nof these unmeasured\t{unmeasured}\nexcluded\t{excluded}\n",
        covered.len()
    ))
}

/// The functions that a measurement must look for: replay, then function.
pub(super) fn claims(root: &Path) -> Result<String, String> {
    let rows = parse(CENSUS)?;
    validate(root, &rows, REQUIRED)?;
    let ids = mutators(root)?;
    let mut text = String::new();
    for (row, functions) in rows.iter().zip(assign(&rows, &ids)?) {
        for function in functions.into_iter().filter(|_| row.claims_a_replay()) {
            text.push_str(&format!("{}\t{function}\n", row.test));
        }
    }
    Ok(text)
}

pub(super) fn sync(root: &Path) -> Result<String, String> {
    let rows = parse(CENSUS)?;
    validate(root, &rows, REQUIRED)?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    Ok(render(&rows, &assigned))
}
