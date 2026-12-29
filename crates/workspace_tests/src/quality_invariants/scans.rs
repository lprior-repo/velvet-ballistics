use super::syntax;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    String::from_utf8(out.stdout).map_err(|e| e.to_string())
}

fn sources(changed: bool) -> Result<BTreeSet<String>, String> {
    let tracked = if changed {
        let base = git(&["merge-base", "origin/main", "HEAD"])?;
        git(&[
            "diff",
            "--name-only",
            "--diff-filter=ACMRT",
            "-z",
            base.trim(),
            "--",
            "crates",
        ])?
    } else {
        git(&["ls-files", "-z", "--", "crates"])?
    };
    let untracked = git(&[
        "ls-files",
        "--others",
        "--exclude-standard",
        "-z",
        "--",
        "crates",
    ])?;
    Ok(tracked
        .split_terminator('\0')
        .chain(untracked.split_terminator('\0'))
        .filter(|p| p.ends_with(".rs") && p.contains("/src/") && Path::new(p).is_file())
        .map(String::from)
        .collect())
}

fn test_source(path: &str) -> bool {
    path.split('/').any(|part| {
        let stem = part.strip_suffix(".rs").unwrap_or(part);
        matches!(
            stem,
            "tests"
                | "test"
                | "test_util"
                | "test_support"
                | "test_harness"
                | "verification"
                | "proptests"
                | "proptest"
                | "kani"
                | "loom"
        ) || stem.ends_with("_tests")
            || stem.ends_with("_proofs")
            || stem.starts_with("tests_")
            || stem.contains("_tests_")
            || stem.starts_with("proptest_")
            || stem.starts_with("flux_")
    })
}

fn select_rule(pattern: &str) -> Result<&'static str, String> {
    match pattern {
        "yaml" => Ok("no_runtime_yaml"),
        "json" | "serde_json" => Ok("no_runtime_json"),
        "http" => Ok("no_runtime_http"),
        "format" => Ok("no_hot_path_formatting"),
        "allocation" => Ok("no_hot_path_allocation"),
        "get_unchecked" | "slice::from_raw_parts" | "as_usize_index" => Ok("no_unchecked_indexing"),
        _ => Err(format!("unknown scan pattern: {pattern}")),
    }
}

fn package_dirs() -> Result<BTreeMap<String, String>, String> {
    let entries = fs::read_dir("crates").map_err(|e| e.to_string())?;
    let mut dirs = BTreeMap::new();
    for entry in entries {
        let dir = entry.map_err(|e| e.to_string())?.path();
        let manifest = dir.join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let text = fs::read_to_string(manifest).map_err(|e| e.to_string())?;
        let doc: toml::Value = toml::from_str(&text).map_err(|e| e.to_string())?;
        let name = doc
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(toml::Value::as_str)
            .ok_or_else(|| format!("missing package in {}", dir.display()))?;
        dirs.insert(name.to_owned(), format!("{}/src/", dir.display()));
    }
    Ok(dirs)
}

fn parse(path: &str, text: &str) -> Result<syn::File, String> {
    syn::parse_file(text)
        .or_else(|_| syn::parse_file(&format!("impl Fragment {{\n{text}\n}}")))
        .or_else(|_| syn::parse_file(&format!("fn fragment() {{\n{text}\n}}")))
        .map_err(|err| format!("{path}: {err}"))
}

pub(super) fn scan(
    rules: &[&str],
    changed: bool,
    scope: Option<&str>,
    pattern: Option<&str>,
) -> Result<Value, String> {
    let requested = pattern.map(select_rule).transpose()?;
    if let Some(rule) = requested
        && !rules.contains(&rule)
    {
        return Err(format!("{rule} is not part of this scan"));
    }
    let dirs = package_dirs()?;
    let prefix = scope
        .map(|pkg| {
            dirs.get(pkg)
                .ok_or_else(|| format!("unknown package {pkg}"))
        })
        .transpose()?;
    let mut checked = 0usize;
    let mut violations = Vec::new();
    for path in sources(changed)? {
        if prefix.is_some_and(|base| !path.starts_with(base)) || test_source(&path) {
            continue;
        }
        let Some((krate, file)) = path
            .strip_prefix("crates/")
            .and_then(|p| p.split_once("/src/"))
        else {
            continue;
        };
        let runtime = matches!(krate, "vb_core" | "vb_runtime" | "vb_storage" | "vb_ipc");
        let hot = match krate {
            "vb_core" => {
                matches!(file, "engine.rs" | "frame.rs")
                    || file.starts_with("engine/")
                    || file.starts_with("frame/")
            }
            "vb_runtime" => file.starts_with("shard/") || file.starts_with("engine/"),
            _ => false,
        };
        let text = fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let ast = parse(&path, &text)?;
        checked = checked.saturating_add(1);
        for (id, detail) in syntax::inspect(&ast, runtime, hot) {
            if rules.contains(&id) && requested.is_none_or(|r| r == id) {
                violations.push(json!({"id": id, "file": path, "detail": detail}));
            }
        }
    }
    if !changed && checked == 0 {
        return Err("no source files in scan scope".into());
    }
    Ok(scan_report(changed, checked, violations))
}

fn scan_report(changed: bool, checked: usize, violations: Vec<Value>) -> Value {
    let status = if changed && checked == 0 {
        "nothing_scanned"
    } else if violations.is_empty() {
        "pass"
    } else {
        "fail"
    };
    json!({"status": status, "files": checked, "violations": violations})
}

#[cfg(test)]
mod tests {
    use super::scan_report;
    use serde_json::json;

    #[test]
    fn changed_scan_with_no_files_reports_nothing_scanned() {
        let report = scan_report(true, 0, Vec::new());

        assert_eq!(report.get("status"), Some(&json!("nothing_scanned")));
        assert_eq!(report.get("files"), Some(&json!(0)));
    }
}
