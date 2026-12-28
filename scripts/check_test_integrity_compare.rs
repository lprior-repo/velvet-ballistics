//! Compares every changed test file with its base version as a whole.
use super::check_test_integrity_assertions::{
    Change, Counts, Placed, assertions, compare, count, surplus,
};
use super::check_test_integrity_conditions::conditions;
use super::check_test_integrity_diff::{base_file_bytes, current_file_bytes};
use super::check_test_integrity_inputs;
use super::check_test_integrity_reach::Corpus;
use super::{ChangedEntry, Finding, RenamePair, Vcs};
use std::cell::OnceCell;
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
    let corpus = OnceCell::new();
    let reaches = |path: &str, name: &str| {
        corpus
            .get_or_init(|| Corpus::read(root))
            .test_reaches(path, name)
    };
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
            let placed_before = old
                .as_deref()
                .map_or_else(Vec::new, |old| assertions(old_path, old));
            let placed = assertions(path, &new);
            let before = count(&placed_before);
            let after = without_dead_copies(&placed_before, &placed, |name| reaches(path, name));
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

/// What the file asserts now. An assertion that a helper gained counts only if a test reaches the helper.
fn without_dead_copies(
    before: &[Placed],
    after: &[Placed],
    reaches: impl Fn(&str) -> bool,
) -> Counts {
    let helpers = after.iter().filter_map(|placed| placed.helper.as_deref());
    let mut counts = count(after);
    for helper in helpers.collect::<BTreeSet<_>>() {
        let inside = |placed: &&Placed| placed.helper.as_deref() == Some(helper);
        let gained = surplus(
            &count(after.iter().filter(inside)),
            &count(before.iter().filter(inside)),
        );
        if gained.is_empty() || reaches(helper) {
            continue;
        }
        for (assertion, copies) in gained {
            let entry = counts.entry(assertion).or_default();
            *entry = entry.saturating_sub(copies);
        }
    }
    counts
}

fn findings(pair: &Pair, moved: &mut Counts) -> Vec<Finding> {
    let old = pair.old.as_deref();
    let mut out = weaker_runs(pair, old.unwrap_or_default());
    let Some(old) = old else { return out };
    let Change { removed, changed } = compare(&pair.before, &pair.after, moved);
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

/// Tests that end early or run on less, although every assertion is still there.
fn weaker_runs(pair: &Pair, old: &str) -> Vec<Finding> {
    let (skipped, narrowed) =
        check_test_integrity_inputs::compare((&pair.path, old), (&pair.new_path, &pair.new));
    [
        ("SkippedTest", "early_ends", skipped),
        ("NarrowedInput", "changed_inputs", narrowed),
    ]
    .into_iter()
    .filter(|(_, _, notes)| !notes.is_empty())
    .map(|(kind, what, notes)| finding(kind, pair, format!("{what}={}", notes.len()), notes))
    .collect()
}

fn finding(kind: &'static str, pair: &Pair, detail: String, notes: Vec<String>) -> Finding {
    Finding {
        kind,
        path: pair.path.clone(),
        detail,
        notes,
    }
}
