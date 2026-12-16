//! Pure checks over captured libtest output, the required-name manifest and the
//! revision gate. They never run Cargo, so each rule has a direct unit test.
use std::collections::BTreeSet;

/// Tests that may report `ignored` inside a campaign group. Each one runs separately
/// with `--ignored --exact`, so the campaign must not count the skipped report as a pass.
pub(super) const ALLOWED_IGNORED: &[&str] = &[
    "queue::writer::crash_dst::child_flush",
    "queue::writer::crash_dst::replay_survives_second_crash",
    "queue::writer::crash_dst::torn_tail::every_buffered_tail_prefix_recovers_whole_groups",
];

/// The manifest may only grow. Lowering this constant is a reviewable regression.
pub(super) const REQUIRED_MINIMUM: usize = 119;

pub(super) const REQUIRED: &str = include_str!("../required.txt");

pub(super) const UNCLEAN_SUFFIX: &str = " (UNCLEAN TREE — not release evidence)";

/// Returns the count from a `running N test(s)` header.
fn announced(line: &str) -> Option<&str> {
    let (count, unit) = line.strip_prefix("running ")?.split_once(' ')?;
    (unit == "test" || unit == "tests").then_some(count)
}

/// Rejects a log with no test header, or any header announcing zero tests.
/// Cargo exits 0 when a filter matches nothing, so this check is load-bearing.
pub(super) fn selection_problem(log: &str) -> Option<String> {
    let counts: Vec<&str> = log.lines().filter_map(announced).collect();
    if counts.is_empty() {
        return Some("no test selection was reported".into());
    }
    counts
        .iter()
        .any(|count| count.parse::<u64>() == Ok(0))
        .then(|| "the filter selected zero tests".into())
}

/// Returns the name of a reported `ignored` test that is absent from the allow-list.
fn ignored_name(line: &str) -> Option<&str> {
    let (name, status) = line.strip_prefix("test ")?.split_once(" ... ")?;
    (status == "ignored" || status.starts_with("ignored, ")).then_some(name)
}

pub(super) fn ignored_problem(log: &str, allowed: &[&str]) -> Option<String> {
    log.lines().find_map(|line| {
        let name = ignored_name(line)?;
        (!allowed.contains(&name))
            .then(|| format!("test {name} was reported ignored and is not allow-listed"))
    })
}

/// A required name matches a whole test path or a suffix that starts at a `::` boundary.
pub(super) fn path_matches(reported: &str, required: &str) -> bool {
    !required.is_empty()
        && (reported == required
            || reported
                .strip_suffix(required)
                .is_some_and(|prefix| prefix.ends_with("::")))
}

/// Checks the manifest shape: no blank lines, no duplicates, and at least the pinned count.
pub(super) fn manifest_problem(text: &str) -> Option<String> {
    let mut seen = BTreeSet::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            return Some("required.txt contains a blank line".into());
        }
        if !seen.insert(line) {
            return Some(format!("required.txt repeats {line}"));
        }
    }
    (seen.len() < REQUIRED_MINIMUM).then(|| {
        format!(
            "required.txt has {} entries, below the pinned minimum {REQUIRED_MINIMUM}",
            seen.len()
        )
    })
}

/// A revision is unclean when it is unknown, unavailable, or has tracked changes.
pub(super) fn unclean(revision: &str) -> bool {
    revision == "unavailable" || revision.ends_with("-unknown") || revision.ends_with("-dirty")
}

/// Release evidence needs a clean revision unless the caller explicitly allows dirty trees.
pub(super) fn release_gate(release: bool, revision: &str, allow_dirty: bool) -> Result<(), String> {
    if release && unclean(revision) && !allow_dirty {
        return Err(format!(
            "release refuses revision {revision}: not release evidence (set VB_DST_ALLOW_DIRTY=1 to run anyway)"
        ));
    }
    Ok(())
}

/// A dirty-tree override permits local runs, never a change of revision mid-run.
pub(super) fn require_same_revision(start: &str, end: &str) -> Result<(), String> {
    if start != end {
        return Err(format!(
            "DST revision changed from {start} to {end} during the campaign"
        ));
    }
    Ok(())
}

/// Local checks may finish after drift, but their output cannot be release evidence.
pub(super) fn completion_line(
    release: bool,
    start: &str,
    end: &str,
    allow_dirty: bool,
    passed: usize,
) -> Result<String, String> {
    release_gate(release, start, allow_dirty)?;
    if release {
        require_same_revision(start, end)?;
    }
    let line = format!("DST complete, {passed} distinct passing tests");
    Ok(if unclean(start) || start != end {
        format!("{line}{UNCLEAN_SUFFIX}")
    } else {
        line
    })
}

#[cfg(test)]
mod tests;
