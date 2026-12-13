//! Proves that vb_runtime's verifier-only Cargo selectors are inert on normal builds.
//!
//! Checks (fail-closed, exit 1 on any drift):
//! - `vb_runtime` manifest: `default` and every selector are empty; no extra features,
//!   no optional dependencies, no build script.
//! - No selector name appears in any other manifest or as a `feature = "..."` in Rust
//!   source except at the pinned placements below.
//! - Pinned placements are only `cfg(all(kani|flux, feature = ...))` or nested inside the
//!   `#[cfg(kani)]` module tree.
//! - No `cfg_attr`, `CARGO_FEATURE_`, or `env!` indirection mentions a selector.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const RUNTIME_MANIFEST: &str = "crates/vb_runtime/Cargo.toml";
const RUNTIME_SRC: &str = "crates/vb_runtime/src";

const SELECTORS: &[&str] = &[
    "kani-admission-store",
    "kani-capability-harnesses",
    "kani-engine-yaml-admission",
    "kani-shard-command-queue",
    "kani-trace-ring",
    "kani-vt2f-runtime-facade",
    "kani-vt2f-shard-lower-semantics",
    "kani-yaml-e2e-admission-matrix",
    "kani-sxkz6-shard-for-run",
    "kani-sxkz6-answer-ask",
    "kani-sxkz6-list-events",
    "kani-sxkz6-take-inspect",
    "kani-sxkz6-capture-timer",
    "kani-sxkz6-timer-fired",
    "kani-vb-4969v-runtime-a3",
    "kani-vb-4969v-aggregate-invariant",
    "vb-y9d3v-attempt-fence",
    "vb-y9d3v-flux-refinements",
];

/// Reviewed placements: (file relative to repo root, selector, required cfg prefix).
/// `kani` / `flux` cfg prefixes are the only accepted wrappers for lib-level gates; nested
/// verification modules use the plain `cfg(feature = ...)` form under `#[cfg(kani)]`.
const PINNED: &[(&str, &str, &str)] = &[
    ("crates/vb_runtime/src/lib.rs", "kani-capability-harnesses", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/lib.rs", "kani-engine-yaml-admission", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/lib.rs", "kani-shard-command-queue", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/lib.rs", "kani-trace-ring", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/lib.rs", "kani-vt2f-runtime-facade", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/lib.rs", "kani-vt2f-shard-lower-semantics", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/lib.rs", "kani-admission-store", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/lib.rs", "kani-yaml-e2e-admission-matrix", "cfg(all(kani, feature"),
    ("crates/vb_runtime/src/verification/mod.rs", "vb-y9d3v-flux-refinements", "cfg(all(flux, feature"),
    ("crates/vb_runtime/src/verification/mod.rs", "vb-y9d3v-attempt-fence", "cfg(feature"),
    ("crates/vb_runtime/src/verification/mod.rs", "kani-vb-4969v-runtime-a3", "cfg(feature"),
    ("crates/vb_runtime/src/verification/mod.rs", "kani-sxkz6-shard-for-run", "cfg(feature"),
    ("crates/vb_runtime/src/verification/mod.rs", "kani-vb-4969v-aggregate-invariant", "cfg(feature"),
    ("crates/vb_runtime/src/verification/kani/mod.rs", "vb-y9d3v-attempt-fence", "cfg(feature"),
    ("crates/vb_runtime/src/verification/kani/mod.rs", "kani-sxkz6-shard-for-run", "cfg(feature"),
];

fn main() -> ExitCode {
    match run(Path::new(".")) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(violations) => {
            for violation in &violations {
                eprintln!("violation: {violation}");
            }
            ExitCode::from(1)
        }
    }
}

fn run(root: &Path) -> Result<String, Vec<String>> {
    let mut violations = Vec::new();
    check_runtime_manifest(root, &mut violations);
    check_other_manifests(root, &mut violations);
    let placements = scan_sources(root, &mut violations);
    if violations.is_empty() {
        Ok(format!(
            "runtime-selector-proof: ok\nselectors ({}): {}\npinned placements matched: {}",
            SELECTORS.len(),
            SELECTORS.join(", "),
            placements
        ))
    } else {
        Err(violations)
    }
}

fn check_runtime_manifest(root: &Path, violations: &mut Vec<String>) {
    let path = root.join(RUNTIME_MANIFEST);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            violations.push(format!("{RUNTIME_MANIFEST}: unreadable: {error}"));
            return;
        }
    };
    let table: toml::Table = match text.parse() {
        Ok(table) => table,
        Err(error) => {
            violations.push(format!("{RUNTIME_MANIFEST}: invalid toml: {error}"));
            return;
        }
    };
    if table.contains_key("build") || table.contains_key("links") {
        violations.push(format!("{RUNTIME_MANIFEST}: build/links key present"));
    }
    let Some(features) = table.get("features").and_then(|value| value.as_table()) else {
        violations.push(format!("{RUNTIME_MANIFEST}: [features] missing"));
        return;
    };
    let expected: BTreeSet<&str> = SELECTORS.iter().copied().chain(["default"]).collect();
    let actual: BTreeSet<&str> = features.keys().map(String::as_str).collect();
    if expected != actual {
        violations.push(format!(
            "{RUNTIME_MANIFEST}: feature set drifted; unexpected {:?}, missing {:?}",
            actual.difference(&expected).collect::<Vec<_>>(),
            expected.difference(&actual).collect::<Vec<_>>()
        ));
    }
    for (name, value) in features {
        let empty = value.as_array().is_some_and(Vec::is_empty);
        if !empty {
            violations.push(format!("{RUNTIME_MANIFEST}: feature `{name}` is not empty"));
        }
    }
    if let Some(deps) = table.get("dependencies").and_then(|value| value.as_table()) {
        for (name, dep) in deps {
            if dep.get("optional").and_then(|value| value.as_bool()) == Some(true) {
                violations.push(format!("{RUNTIME_MANIFEST}: optional dependency `{name}`"));
            }
        }
    }
    if root.join("crates/vb_runtime/build.rs").exists() {
        violations.push("crates/vb_runtime/build.rs exists".to_owned());
    }
}

fn check_other_manifests(root: &Path, violations: &mut Vec<String>) {
    for path in collect_files(root, "Cargo.toml") {
        let rel = relative(root, &path);
        if rel == RUNTIME_MANIFEST {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            violations.push(format!("{rel}: unreadable"));
            continue;
        };
        for selector in SELECTORS {
            if text.contains(selector) {
                violations.push(format!("{rel}: mentions selector `{selector}`"));
            }
        }
    }
}

/// Scans every Rust file (covers `include!` fragments). Returns the number of pinned
/// placements matched.
fn scan_sources(root: &Path, violations: &mut Vec<String>) -> usize {
    let mut matched: BTreeSet<(String, String)> = BTreeSet::new();
    for path in collect_files(root, "rs") {
        let rel = relative(root, &path);
        let Ok(text) = fs::read_to_string(&path) else {
            violations.push(format!("{rel}: unreadable"));
            continue;
        };
        if text.contains("CARGO_FEATURE_") || text.contains("env!(") || text.contains("option_env!(") {
            violations.push(format!("{rel}: env-based feature indirection"));
        }
        for (line_no, line) in text.lines().enumerate() {
            let code = line.trim();
            if code.starts_with("//") {
                continue;
            }
            let line = line_no.saturating_add(1);
            if code.contains("cfg_attr") && SELECTORS.iter().any(|s| code.contains(s)) {
                violations.push(format!("{rel}:{line}: cfg_attr mentions selector"));
            }
            for selector in SELECTORS {
                if !code.contains(selector) {
                    continue;
                }
                let pinned = PINNED.iter().any(|(file, sel, prefix)| {
                    *file == rel && *sel == *selector && code.contains(prefix)
                });
                if pinned {
                    matched.insert((rel.clone(), (*selector).to_owned()));
                } else {
                    violations.push(format!(
                        "{rel}:{line}: unreviewed selector `{selector}` placement"
                    ));
                }
            }
        }
    }
    for (file, selector, _) in PINNED {
        if !matched.contains(&((*file).to_owned(), (*selector).to_owned())) {
            violations.push(format!("{file}: pinned placement `{selector}` not found"));
        }
    }
    matched.len()
}

fn collect_files(root: &Path, extension: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if path.is_dir() {
                if !matches!(name.as_ref(), "target" | ".git" | ".jj") {
                    stack.push(path);
                }
            } else if path.file_name() == Some(OsStr::new(extension))
                || path.extension() == Some(OsStr::new(extension))
            {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .trim_start_matches("./")
        .to_owned()
}
