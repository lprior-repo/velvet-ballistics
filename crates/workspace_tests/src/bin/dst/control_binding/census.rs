use std::collections::BTreeMap;
use std::path::Path;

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

use manifest::{assign, mutators, parse, render, validate, verify};

pub(super) fn bindings(root: &Path) -> Result<Vec<Binding>, String> {
    let rows = parse(include_str!("../census.tsv"))?;
    validate(root, &rows, include_str!("../required.txt"))?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    verify(&rows, &assigned)?;
    let names: BTreeMap<&str, &str> = ids
        .iter()
        .map(|(id, name)| (id.as_str(), name.as_str()))
        .collect();
    let mut bindings = Vec::new();
    for (row, row_ids) in rows.iter().zip(assigned) {
        if !row.bound {
            continue;
        }
        for source_id in row_ids {
            if !names.contains_key(source_id) {
                return Err(format!(
                    "census row {} assigned unknown mutator {source_id}",
                    row.key
                ));
            }
            bindings.push(Binding {
                source_id: source_id.to_owned(),
                census_key: row.key.clone(),
                model: row.tla.clone(),
                verification: row.test.clone(),
            });
        }
    }
    Ok(bindings)
}

pub(super) fn sync(root: &Path) -> Result<String, String> {
    let rows = parse(include_str!("../census.tsv"))?;
    validate(root, &rows, include_str!("../required.txt"))?;
    let ids = mutators(root)?;
    let assigned = assign(&rows, &ids)?;
    Ok(render(&rows, &assigned))
}
