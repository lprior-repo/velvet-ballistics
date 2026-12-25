use super::check_test_integrity_assertions::scopes;
use super::check_test_integrity_commands::git_output_bytes;
use super::check_test_integrity_diff::{base_file_bytes, current_file_bytes, path_diff_bytes};
use super::check_test_integrity_paths::{
    has_compile_only, has_exact_assertion, has_ignore_or_skip, has_test_decl, has_weak_assertion,
    is_behavior_test_path, is_test_path,
};
use super::{ChangedEntry, Finding, RenamePair, Vcs};
use std::path::Path;

/// Answers whether the added line with this number switches a test off.
struct SkipRule {
    whole_file: bool,
    attribute_only: bool,
    test_lines: Vec<std::ops::RangeInclusive<usize>>,
}

impl SkipRule {
    fn new(path: &str, text: &str) -> Self {
        let line = |offset: usize| {
            text.get(..offset)
                .map_or(1, |head| head.matches('\n').count().saturating_add(1))
        };
        let test_lines = scopes(path, text)
            .into_iter()
            .map(|scope| line(scope.start)..=line(scope.end))
            .collect();
        let whole_file = is_behavior_test_path(path);
        Self {
            whole_file,
            attribute_only: !whole_file && is_test_path(path),
            test_lines,
        }
    }

    fn covers(&self, line: usize) -> bool {
        self.whole_file || self.test_lines.iter().any(|lines| lines.contains(&line))
    }

    fn skips(&self, line: usize, text: &str) -> bool {
        if self.attribute_only {
            return text.contains("#[ignore");
        }
        self.covers(line) && has_ignore_or_skip(text)
    }
}

fn hunk_start(header: &str) -> Option<usize> {
    let added = header
        .split_whitespace()
        .find_map(|word| word.strip_prefix('+'))?;
    added.split(',').next()?.parse().ok()
}

fn scan_diff(diff: &str, removed_path: &str, added_path: &str, rule: &SkipRule) -> Vec<Finding> {
    let mut removed_test_decl = 0usize;
    let mut added_test_decl = 0usize;
    let mut removed_exact = 0usize;
    let mut added_exact = 0usize;
    let mut added_weak = 0usize;
    let mut findings = Vec::new();
    let mut next_line = 0usize;
    let mut in_hunk = false;

    for line in diff.lines() {
        if line.starts_with("@@ ") {
            next_line = hunk_start(line).unwrap_or(0);
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            continue;
        }
        if line.starts_with('-') {
            if let Some(payload) = line.strip_prefix('-') {
                if has_test_decl(payload) {
                    removed_test_decl += 1;
                }
                if has_exact_assertion(payload) {
                    removed_exact += 1;
                }
            }
        } else if line.starts_with('+') {
            let line_number = next_line;
            next_line = next_line.saturating_add(1);
            if let Some(payload) = line.strip_prefix('+') {
                if has_test_decl(payload) {
                    added_test_decl += 1;
                }
                if rule.skips(line_number, payload) {
                    findings.push(Finding {
                        kind: "IgnoredOrSkippedTest",
                        path: added_path.to_owned(),
                        detail: payload.trim().to_owned(),
                        notes: Vec::new(),
                    });
                }
                if !rule.attribute_only && rule.covers(line_number) && has_compile_only(payload) {
                    findings.push(Finding {
                        kind: "CompileOnlyReplacement",
                        path: added_path.to_owned(),
                        detail: payload.trim().to_owned(),
                        notes: Vec::new(),
                    });
                }
                if has_exact_assertion(payload) {
                    added_exact += 1;
                }
                if has_weak_assertion(payload) {
                    added_weak += 1;
                }
            }
        }
    }

    if added_test_decl < removed_test_decl {
        findings.push(Finding {
            kind: "DeletedTestDeclaration",
            path: removed_path.to_owned(),
            detail: format!(
                "removed_declarations={removed_test_decl} added_declarations={added_test_decl}"
            ),
            notes: Vec::new(),
        });
    }
    if added_exact < removed_exact || (removed_exact > 0 && added_weak > 0) {
        findings.push(Finding {
            kind: "WeakenedAssertion",
            path: removed_path.to_owned(),
            detail: format!(
                "removed_exact={removed_exact} added_exact={added_exact} added_weak={added_weak}"
            ),
            notes: Vec::new(),
        });
    }

    findings
}

pub(crate) fn scan_changed_entry(
    root: &Path,
    base: &str,
    entry: &ChangedEntry,
    vcs: Vcs,
) -> Result<Vec<Finding>, String> {
    let is_delete = entry.status == b'D';
    let path = if is_delete {
        entry.old_path.as_str()
    } else {
        entry.new_path.as_str()
    };
    let is_test = is_test_path(path);

    let base_bytes = if entry.status == b'A' {
        None
    } else {
        base_file_bytes(root, base, path, vcs)
    };
    let base_has_tests = base_bytes.as_ref().map_or(false, |bytes| {
        std::str::from_utf8(bytes).map_or(false, |text| {
            has_test_decl(text) || has_exact_assertion(text)
        })
    });
    let current_bytes = if is_delete {
        None
    } else {
        current_file_bytes(root, path)
    };
    let current_has_tests = current_bytes.as_deref().is_some_and(content_has_tests);
    if !is_test && !base_has_tests && !current_has_tests {
        return Ok(Vec::new());
    }
    let base_invalid = base_bytes
        .as_ref()
        .map_or(false, |bytes| std::str::from_utf8(bytes).is_err());
    let current_invalid = current_bytes
        .as_ref()
        .map_or(false, |bytes| std::str::from_utf8(bytes).is_err());
    if base_invalid || current_invalid {
        return Ok(vec![Finding {
            kind: "NonUtf8TestFile",
            path: path.to_owned(),
            detail: "relevant test file contains non-UTF8 bytes".to_owned(),
            notes: Vec::new(),
        }]);
    }

    let diff = match (entry.status, current_bytes.as_deref()) {
        (b'A', Some(bytes)) => added_file_diff(bytes),
        _ => path_diff_bytes(root, base, path, vcs)?,
    };
    let text = match String::from_utf8(diff) {
        Ok(text) => text,
        Err(_) => {
            return Ok(vec![Finding {
                kind: "NonUtf8TestFile",
                path: path.to_owned(),
                detail: "relevant test file contains non-UTF8 bytes".to_owned(),
                notes: Vec::new(),
            }]);
        }
    };
    let current = current_bytes.as_deref().map_or_else(String::new, |bytes| {
        String::from_utf8_lossy(bytes).into_owned()
    });
    let mut findings = scan_diff(&text, path, path, &SkipRule::new(path, &current));
    if is_delete {
        findings.push(Finding {
            kind: "DeletedTestFile",
            path: path.to_owned(),
            detail: "deleted file contained tests or test assertions".to_owned(),
            notes: Vec::new(),
        });
    }
    Ok(findings)
}

/// An added file as a diff. Git gives none for a file that it does not track yet.
fn added_file_diff(bytes: &[u8]) -> Vec<u8> {
    let mut diff = b"@@ -0,0 +1 @@\n".to_vec();
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        diff.push(b'+');
        diff.extend_from_slice(line);
    }
    diff
}

fn content_has_tests(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).map_or(false, |text| {
        has_test_decl(text) || has_exact_assertion(text)
    })
}

fn count_signals(text: &str) -> (usize, usize) {
    let mut decls = 0usize;
    let mut exact = 0usize;
    for line in text.lines() {
        if has_test_decl(line) {
            decls += 1;
        }
        if has_exact_assertion(line) {
            exact += 1;
        }
    }
    (decls, exact)
}

fn deletion_findings(path: &str, base_bytes: Option<&[u8]>) -> Vec<Finding> {
    let mut findings = vec![Finding {
        kind: "DeletedTestFile",
        path: path.to_owned(),
        detail: "deleted file contained tests or test assertions".to_owned(),
        notes: Vec::new(),
    }];
    if let Some(bytes) = base_bytes {
        if let Ok(text) = std::str::from_utf8(bytes) {
            let (decls, exact) = count_signals(text);
            if decls > 0 {
                findings.push(Finding {
                    kind: "DeletedTestDeclaration",
                    path: path.to_owned(),
                    detail: format!("removed_declarations={decls} added_declarations=0"),
                    notes: Vec::new(),
                });
            }
            if exact > 0 {
                findings.push(Finding {
                    kind: "WeakenedAssertion",
                    path: path.to_owned(),
                    detail: format!("removed_exact={exact} added_exact=0 added_weak=0"),
                    notes: Vec::new(),
                });
            }
        }
    }
    findings
}

fn rename_pair_diff_bytes(
    root: &Path,
    base: &str,
    old: &str,
    new: &str,
    vcs: Vcs,
) -> Result<Vec<u8>, String> {
    match vcs {
        Vcs::Git => git_output_bytes(
            &[
                "diff",
                "--find-renames",
                "--text",
                "--no-ext-diff",
                "--no-textconv",
                "--unified=0",
                base,
                "--",
                old,
                new,
            ],
            root,
        ),
        Vcs::Jj => Err(format!(
            "jj per-pair rename diff for {old} -> {new} is unsupported (fail-closed)"
        )),
    }
}

pub(crate) fn scan_rename_pair(
    root: &Path,
    base: &str,
    pair: &RenamePair,
    vcs: Vcs,
) -> Result<Vec<Finding>, String> {
    let old = &pair.old_path;
    let new = &pair.new_path;
    let old_is_test = is_test_path(old);
    let old_bytes = base_file_bytes(root, base, old, vcs);
    let old_has_tests = old_bytes.as_ref().map_or(false, |b| content_has_tests(b));
    if !old_is_test && !old_has_tests {
        return Ok(Vec::new());
    }

    let new_bytes = current_file_bytes(root, new);
    let new_is_test = is_test_path(new);

    let old_invalid = old_bytes
        .as_ref()
        .map_or(false, |b| std::str::from_utf8(b).is_err());
    let new_invalid = new_bytes
        .as_ref()
        .map_or(false, |b| std::str::from_utf8(b).is_err());
    if old_invalid || new_invalid {
        return Ok(vec![Finding {
            kind: "NonUtf8TestFile",
            path: old.clone(),
            detail: "relevant test file contains non-UTF8 bytes".to_owned(),
            notes: Vec::new(),
        }]);
    }

    if old_is_test && !new_is_test {
        return Ok(deletion_findings(old, old_bytes.as_deref()));
    }

    if old_bytes == new_bytes {
        return Ok(Vec::new());
    }
    let patch = rename_pair_diff_bytes(root, base, old, new, vcs)?;
    let text = String::from_utf8(patch)
        .map_err(|_| format!("non-UTF8 rename diff for {old} -> {new} (fail-closed)"))?;
    if !text.contains("rename from") || !text.contains("rename to") {
        return Err(format!(
            "rename pair {old} -> {new} could not be resolved as a rename (fail-closed)"
        ));
    }
    let current = new_bytes.map_or_else(String::new, |bytes| {
        String::from_utf8_lossy(&bytes).into_owned()
    });
    Ok(scan_diff(&text, old, new, &SkipRule::new(new, &current)))
}
