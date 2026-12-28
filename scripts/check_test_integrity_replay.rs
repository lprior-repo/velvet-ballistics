//! Fixture files that tests replay row by row. A test that reads fewer rows checks less.
use super::check_test_integrity_diff::{base_file_bytes, current_file_bytes};
use super::{ChangedEntry, Finding, RenamePair, Vcs};
use std::collections::BTreeSet;
use std::path::Path;

pub(crate) fn shrunk_fixtures(
    root: &Path,
    base: &str,
    entries: &[ChangedEntry],
    renames: &[RenamePair],
    vcs: Vcs,
) -> Vec<Finding> {
    let changed = entries.iter().filter(|entry| entry.status != b'A');
    let changed = changed.map(|entry| {
        let renamed = renames.iter().find(|pair| pair.old_path == entry.old_path);
        (
            entry.old_path.as_str(),
            renamed.map_or(entry.old_path.as_str(), |pair| pair.new_path.as_str()),
        )
    });
    changed
        .filter(|(old, _)| is_fixture(old))
        .filter_map(|(old, new)| {
            let before = rows(&base_file_bytes(root, base, old, vcs)?);
            let after = current_file_bytes(root, new).map_or_else(BTreeSet::new, |now| rows(&now));
            (after.len() < before.len()).then(|| Finding {
                kind: "ShrunkFixture",
                path: old.to_owned(),
                detail: format!("rows_before={} rows_after={}", before.len(), after.len()),
                notes: Vec::new(),
            })
        })
        .collect()
}

fn is_fixture(path: &str) -> bool {
    path.contains("/fixtures/") && !path.ends_with(".rs")
}

/// The different rows, because a repeated row checks nothing new.
fn rows(bytes: &[u8]) -> BTreeSet<Vec<u8>> {
    let lines = bytes.split(|byte| *byte == b'\n').map(<[u8]>::trim_ascii);
    lines
        .filter(|line| !line.is_empty())
        .map(<[u8]>::to_vec)
        .collect()
}
