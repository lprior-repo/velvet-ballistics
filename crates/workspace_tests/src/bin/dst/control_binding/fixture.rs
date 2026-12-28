use super::expectations::expected_domain;
use super::{Domains, Key, key};
use std::collections::BTreeSet;

fn consistent_effect(
    layer: &str,
    owner: &str,
    before: &str,
    op: &str,
    result: &str,
    after: &str,
) -> bool {
    match (layer, owner, result) {
        ("AnswerGuard", _, "Stale")
        | ("HistoryGuard", _, "ReplayCorruption")
        | ("Step", "FrameMissingStep", "OutOfBounds")
        | ("Step", "Frame", "Invalid")
        | ("Journal", _, "Invalid" | "Stale" | "Duplicate")
        | ("Shard", "Missing", "NotFound")
        | ("Shard", "Terminal", "AlreadyExists") => after == before,
        ("Shard", _, "TerminalSplit") => op == "Failed" && after == before,
        ("Step", "Frame", "Ok") => after == op,
        ("Lifecycle", _, "Ok" | "Invalid") => {
            after
                == if matches!(before, "Completed" | "Cancelled") {
                    "Terminal"
                } else {
                    "Nonterminal"
                }
        }
        ("Journal", _, _) => matches!(
            (op, result, after),
            ("Cancel", "AppendRunCancelled", "Cancelled")
                | ("Resume", "AppendRunResumed", "Active")
                | ("Retry", "AppendRunRetried", "Active")
                | ("Answer", "AppendRunAnswered", "Completed")
        ),
        ("Shard", _, "Ok") => match op {
            "Fail" | "DriveFinished" | "TerminalRemove" => after == "None",
            _ if matches!(owner, "Missing" | "Terminal") => false,
            "Submit" => after == "Initial",
            "Resume" => after == "Resuming",
            "DriveContinue" => after == "Running",
            "ResumeRollback" | "AwaitAction" | "AwaitTimer" => after == "Resumable",
            "Initial" | "Running" | "Resumable" | "Resuming" => after == op,
            _ => false,
        },
        _ => false,
    }
}

fn fixture_keys(fixture: &str) -> Result<BTreeSet<Key>, String> {
    let mut keys = BTreeSet::new();
    if fixture.lines().next().is_none() {
        return Err("fixture is empty".into());
    }
    for (line_number, row) in fixture.lines().enumerate() {
        let fields: Vec<_> = row.split('\t').collect();
        let [layer, owner, before, op, outcome, after] = fields.as_slice() else {
            return Err(format!(
                "fixture line {} must have six tab-separated fields: {row}",
                line_number.saturating_add(1)
            ));
        };
        if !consistent_effect(layer, owner, before, op, outcome, after) {
            return Err(format!("inconsistent control effect: {row}"));
        }
        let item = key(layer, owner, before, op);
        if !keys.insert(item.clone()) {
            return Err(format!(
                "duplicate keyed operation on fixture line {}: {item:?}",
                line_number.saturating_add(1)
            ));
        }
    }
    Ok(keys)
}

pub(super) fn check_fixture(fixture: &str, expected: &BTreeSet<Key>) -> Result<(), String> {
    let actual = fixture_keys(fixture)?;
    if &actual == expected {
        return Ok(());
    }
    let missing: Vec<_> = expected.difference(&actual).take(8).collect();
    let unexpected: Vec<_> = actual.difference(expected).take(8).collect();
    Err(format!(
        "missing keyed operations (first {}): {missing:?}; unexpected keyed operations (first {}): {unexpected:?}",
        expected.difference(&actual).count(),
        actual.difference(expected).count()
    ))
}

pub(super) fn mutation_controls(
    fixture: &str,
    domains: &Domains,
    expected: &BTreeSet<Key>,
) -> Result<(), String> {
    let mut lines = fixture.lines();
    let _removed = lines.next().ok_or("fixture is empty")?;
    let without_first = lines.collect::<Vec<_>>().join("\n");
    require_rejected("removed fixture transition", &without_first, expected)?;

    let first = fixture.lines().next().ok_or("fixture is empty")?;
    let fields: Vec<_> = first.split('\t').collect();
    let [layer, owner, before, op, outcome, after] = fields.as_slice() else {
        return Err("first fixture row does not have six fields".into());
    };
    for (label, result, next) in [
        ("changed refusal result", "Ok", *after),
        ("changed refusal state", *outcome, "Completed"),
    ] {
        let changed =
            format!("{layer}\t{owner}\t{before}\t{op}\t{result}\t{next}\n{without_first}");
        require_rejected(label, &changed, expected)?;
    }
    let mut unexpected_op = "ControlInventoryUnexpectedOperation".to_owned();
    while expected.contains(&key(layer, owner, before, &unexpected_op)) {
        unexpected_op.push('_');
    }
    let with_unexpected =
        format!("{layer}\t{owner}\t{before}\t{unexpected_op}\t{outcome}\t{after}\n{without_first}");
    require_rejected("unexpected fixture transition", &with_unexpected, expected)?;

    let mut changed_domains = domains.clone();
    let mut mutation_state = "ControlInventoryMutationState".to_owned();
    while changed_domains.step_states.contains(&mutation_state) {
        mutation_state.push('_');
    }
    changed_domains.step_states.push(mutation_state);
    let changed_expected = expected_domain(&changed_domains)?;
    require_rejected("changed production enum domain", fixture, &changed_expected)
}

fn require_rejected(label: &str, fixture: &str, expected: &BTreeSet<Key>) -> Result<(), String> {
    if check_fixture(fixture, expected).is_err() {
        Ok(())
    } else {
        Err(format!("{label} was accepted"))
    }
}
