//! `test-plan`: lists required tests for a phase (`--phase N`), or fails when
//! any required test is not runnable under nextest (`--missing`).

use serde_yaml::Value;

use super::args::PhaseSelector;
use super::nextest::Listing;
use super::registry::{self, Invariant, TestEntry};
use super::{Failure, count, key, ok_map};

pub(crate) fn run(root: &str, selector: PhaseSelector) -> Result<Value, Failure> {
    let tests = registry::load_tests(root)?;
    let invariants = registry::load_invariants(root)?;
    let (phase_filter, label) = match selector {
        PhaseSelector::Phase(n) => (Some(n), format!("phase {n}")),
        PhaseSelector::Missing => (None, "all phases".to_owned()),
    };
    let selected: Vec<TestEntry> = tests
        .into_iter()
        .filter(|t| phase_filter.is_none_or(|p| t.phase == p))
        .collect();
    if selected.is_empty() {
        return Err(Failure::gate(format!(
            "no required tests registered for {label}"
        )));
    }
    for test in &selected {
        check_invariant_ref(test, &invariants)?;
    }

    let listing = Listing::load(root)?;
    let mut rows = Vec::new();
    let mut missing = Vec::new();
    for test in &selected {
        let presence = listing.presence(&test.krate, &test.full_name());
        if !presence.is_runnable() {
            missing.push(format!(
                "{} {} ({})",
                test.krate,
                test.full_name(),
                presence.label()
            ));
        }
        if phase_filter.is_some() || !presence.is_runnable() {
            rows.push(row(test, presence.label())?);
        }
    }

    if phase_filter.is_none() && !missing.is_empty() {
        return Err(Failure::gate(format!(
            "{} required tests are not runnable: {}",
            missing.len(),
            missing.join("; ")
        )));
    }
    Ok(ok_map(vec![
        ("selector", key(&label)),
        ("total", count(selected.len())),
        ("missing", count(missing.len())),
        ("tests", Value::Sequence(rows)),
    ]))
}

/// A test's invariant must be a mechanical invariant id or a contract clause id.
pub(crate) fn check_invariant_ref(
    test: &TestEntry,
    invariants: &[Invariant],
) -> Result<(), Failure> {
    let known = invariants.iter().any(|i| i.id == test.invariant)
        || registry::is_clause_id(&test.invariant);
    if known {
        Ok(())
    } else {
        Err(Failure::gate(format!(
            "test {} references unknown invariant: {}",
            test.full_name(),
            test.invariant
        )))
    }
}

/// Serializes a registry record and adds its nextest presence.
pub(crate) fn row(test: &TestEntry, presence: &str) -> Result<Value, Failure> {
    let mut value = serde_yaml::to_value(test)
        .map_err(|e| Failure::gate(format!("serialize test {}: {e}", test.full_name())))?;
    let Value::Mapping(map) = &mut value else {
        return Err(Failure::gate(format!(
            "test {} did not serialize to a mapping",
            test.full_name()
        )));
    };
    map.insert(key("presence"), key(presence));
    Ok(value)
}
