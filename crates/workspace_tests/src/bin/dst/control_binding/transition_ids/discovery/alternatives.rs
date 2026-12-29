//! Test-only proposals. These pairs are not source IDs or execution evidence.
use super::super::{parse_action_bindings, require_next_action};
use super::{Inventory, inventory, missing};
use std::path::Path;

type Row<'a> = (&'a str, &'a str);

fn check(expected: &Inventory, rows: &[Row<'_>]) -> Result<(), String> {
    let mut offered = Inventory::new();
    for &(model, action) in rows {
        if !expected
            .get(model)
            .is_some_and(|names| names.contains(action))
        {
            return Err(format!("stale: {model}.{action}"));
        }
        if !offered
            .entry(model.into())
            .or_default()
            .insert(action.into())
        {
            return Err(format!("duplicate: {model}.{action}"));
        }
    }
    let absent = missing(expected, &offered);
    if !absent.is_empty() {
        return Err(format!("missing: {absent:?}"));
    }
    Ok(())
}

fn live_alternatives() -> Result<Inventory, String> {
    let mut expected = inventory()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (model, binding) in parse_action_bindings(super::super::super::ACTION_BINDINGS)? {
        require_next_action(&root, &model, &binding)?;
        let leaves = expected
            .get_mut(&model)
            .ok_or_else(|| format!("lost {model}"))?;
        if leaves.is_empty() {
            // Keep inline Next models without inventing named sub-actions.
            if binding != "Next" {
                return Err(format!("no alternatives for {model}.{binding}"));
            }
            leaves.insert(binding);
        }
    }
    Ok(expected)
}

fn rows_for(expected: &Inventory) -> Vec<Row<'_>> {
    expected
        .iter()
        .flat_map(|(model, names)| {
            names
                .iter()
                .map(move |name| (model.as_str(), name.as_str()))
        })
        .collect()
}

#[test]
fn alternatives_are_scoped_to_their_model() -> Result<(), String> {
    let expected = Inventory::from([
        (
            "A".into(),
            super::discover("Go == x' = 1\nStay == UNCHANGED x\nNext == Go \\/ Stay"),
        ),
        ("B".into(), super::discover("Go == y' = 2\nNext == Go")),
    ]);
    check(&expected, &[("B", "Go"), ("A", "Stay"), ("A", "Go")])?;
    let moved = [("B", "Go"), ("B", "Stay"), ("A", "Go")];
    if check(&expected, &moved) != Err("stale: B.Stay".into()) {
        return Err("a leaf moved across models without detection".into());
    }
    Ok(())
}

#[test]
fn complete_live_alternatives_preserve_inline_next() -> Result<(), String> {
    let expected = live_alternatives()?;
    let rows = rows_for(&expected);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for &(model, action) in &rows {
        require_next_action(&root, model, action)?;
    }
    if !rows.contains(&("HydrationSignals", "Next")) {
        return Err("inline model lost".into());
    }
    check(&expected, &rows)
}

#[test]
fn reject_extra_and_duplicate_pairs_before_set_collapse() -> Result<(), String> {
    let expected = live_alternatives()?;
    for (row, reason) in [
        (
            ("ActionBoundary", "Resolve"),
            "duplicate: ActionBoundary.Resolve",
        ),
        (
            ("ActionBoundary", "Service"),
            "stale: ActionBoundary.Service",
        ),
        (("RetiredModel", "Resolve"), "stale: RetiredModel.Resolve"),
    ] {
        let mut rows = rows_for(&expected);
        rows.push(row);
        if check(&expected, &rows) != Err(reason.into()) {
            return Err(format!("expected {reason}"));
        }
    }
    Ok(())
}

#[test]
fn reject_omitted_leaf_or_inline_model() -> Result<(), String> {
    let expected = live_alternatives()?;
    for (row, name) in [
        (("ActionBoundary", "Resolve"), "ActionBoundary.Resolve"),
        (("HydrationSignals", "Next"), "HydrationSignals"),
    ] {
        let mut rows = rows_for(&expected);
        rows.retain(|candidate| *candidate != row);
        if check(&expected, &rows) != Err(format!("missing: [\"{name}\"]")) {
            return Err(format!("omission not identified: {name}"));
        }
    }
    Ok(())
}
