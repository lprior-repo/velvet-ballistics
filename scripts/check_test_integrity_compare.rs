//! Compares every changed test file with its base version as a whole.
use super::check_test_integrity_assertions::{Change, Counts, assertions, compare, count, surplus};
use super::check_test_integrity_conditions::conditions;
use super::check_test_integrity_diff::{base_file_bytes, current_file_bytes};
use super::{ChangedEntry, Finding, RenamePair, Vcs};
use std::collections::BTreeSet;
use std::path::Path;

struct Pair {
    path: String,
    new_path: String,
    old: Option<String>,
    new: String,
    before: Counts,
    after: Counts,
}

pub(crate) fn compare_files(
    root: &Path,
    base: &str,
    entries: &[ChangedEntry],
    renames: &[RenamePair],
    vcs: Vcs,
) -> Vec<Finding> {
    let pairs = pairs(root, base, entries, renames, vcs);
    let mut moved = Counts::new();
    for pair in &pairs {
        for (assertion, gained) in surplus(&pair.after, &pair.before) {
            let entry = moved.entry(assertion).or_default();
            *entry = entry.saturating_add(gained);
        }
    }
    pairs
        .iter()
        .flat_map(|pair| findings(pair, &mut moved))
        .collect()
}

fn pairs(
    root: &Path,
    base: &str,
    entries: &[ChangedEntry],
    renames: &[RenamePair],
    vcs: Vcs,
) -> Vec<Pair> {
    let renamed = renames
        .iter()
        .flat_map(|pair| [pair.old_path.as_str(), pair.new_path.as_str()])
        .collect::<BTreeSet<_>>();
    let changed = entries
        .iter()
        .filter(|entry| entry.status != b'D' && !renamed.contains(entry.new_path.as_str()))
        .map(|entry| {
            (
                entry.old_path.as_str(),
                entry.new_path.as_str(),
                entry.status != b'A',
            )
        });
    renames
        .iter()
        .map(|pair| (pair.old_path.as_str(), pair.new_path.as_str(), true))
        .chain(changed)
        .filter(|(_, new, _)| new.ends_with(".rs"))
        .filter_map(|(old_path, path, has_base)| {
            let text = |bytes: Vec<u8>| String::from_utf8(bytes).ok();
            let new = current_file_bytes(root, path).and_then(text)?;
            let old = has_base
                .then(|| base_file_bytes(root, base, old_path, vcs))
                .flatten()
                .and_then(text);
            let before = old
                .as_deref()
                .map_or_else(Counts::new, |old| count(&assertions(old_path, old)));
            let after = count(&assertions(path, &new));
            Some(Pair {
                path: old_path.to_owned(),
                new_path: path.to_owned(),
                old,
                new,
                before,
                after,
            })
        })
        .collect()
}

fn findings(pair: &Pair, moved: &mut Counts) -> Vec<Finding> {
    let Some(old) = pair.old.as_deref() else {
        return Vec::new();
    };
    let Change { removed, changed } = compare(&pair.before, &pair.after, moved);
    let mut out = Vec::new();
    if !removed.is_empty() {
        out.push(finding(
            "RemovedAssertion",
            pair,
            format!("removed_assertions={}", removed.len()),
            removed
                .iter()
                .map(|lost| format!("- {}", lost.text()))
                .collect(),
        ));
    }
    if !changed.is_empty() {
        let notes = changed
            .iter()
            .flat_map(|(old, new)| [format!("- {}", old.text()), format!("+ {}", new.text())])
            .collect();
        out.push(finding(
            "ChangedExpectation",
            pair,
            format!("changed_expectations={}", changed.len()),
            notes,
        ));
    }
    let before = conditions(&pair.path, old);
    let disabled = conditions(&pair.new_path, &pair.new)
        .into_iter()
        .filter(|(condition, count)| before.get(condition).copied().unwrap_or(0) < *count)
        .map(|(condition, _)| condition)
        .collect::<Vec<_>>();
    if !disabled.is_empty() {
        out.push(finding(
            "ConditionalTest",
            pair,
            format!("new_conditions={}", disabled.join("; ")),
            Vec::new(),
        ));
    }
    out
}

fn finding(kind: &'static str, pair: &Pair, detail: String, notes: Vec<String>) -> Finding {
    Finding {
        kind,
        path: pair.path.clone(),
        detail,
        notes,
    }
}
