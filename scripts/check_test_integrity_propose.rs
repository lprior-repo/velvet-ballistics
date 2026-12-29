//! Prints justification rows for findings that a named review has examined.
use super::check_test_integrity_diff::{resolve_base_blob, resolve_current_blob};
use super::{Finding, RenamePair};
use std::collections::BTreeSet;
use std::path::Path;

pub(crate) fn rows(
    root: &Path,
    base: &str,
    findings: &[Finding],
    renames: &[RenamePair],
    review: &str,
    bead: &str,
) -> Result<Vec<String>, String> {
    let absent = || "ABSENT".to_owned();
    let review_blob = resolve_current_blob(root, review)?
        .ok_or_else(|| format!("the review {review} does not exist"))?;
    // The base is fixed for this batch. Emit each ledger identity in first-seen order.
    let mut seen = BTreeSet::new();
    findings
        .iter()
        .filter(|f| seen.insert((&f.path, f.kind, &f.detail)))
        .map(|finding| {
            let old = &finding.path;
            let new = renames
                .iter()
                .find(|pair| pair.old_path == *old)
                .map_or(old, |pair| &pair.new_path);
            let old_blob = resolve_base_blob(root, base, old)?.unwrap_or_else(absent);
            let new_blob = resolve_current_blob(root, new)?.unwrap_or_else(absent);
            let (new, replacement) = if new_blob == "ABSENT" {
                (absent(), "-".to_owned())
            } else {
                (new.clone(), format!("{new}:{new_blob}"))
            };
            Ok([
                base,
                old,
                &old_blob,
                &new,
                &new_blob,
                finding.kind,
                &finding.detail,
                &replacement,
                review,
                &review_blob,
                bead,
            ]
            .join("\t"))
        })
        .collect()
}
