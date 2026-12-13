//! `ai-context`: the working set for one package and topic: mechanical
//! invariants whose `applies_to` covers the package directory, and the
//! registered required tests for that package matching the topic.

use std::fs;
use std::path::Path;

use serde_yaml::Value;

use super::nextest::Listing;
use super::registry::{self, Invariant, TestEntry};
use super::test_plan::{check_invariant_ref, row};
use super::{Failure, key, ok_map};

pub(crate) fn run(root: &str, krate: &str, topic: &str) -> Result<Value, Failure> {
    let tests = registry::load_tests(root)?;
    let invariants = registry::load_invariants(root)?;
    let rel_dir = resolve_package_dir(root, krate)?;
    let needle = topic.to_lowercase();

    let selected: Vec<&TestEntry> = tests
        .iter()
        .filter(|t| {
            t.krate == krate
                && matches_topic(
                    &needle,
                    &[t.name.as_str(), t.module.as_str(), t.invariant.as_str()],
                )
        })
        .collect();
    let listing = Listing::load(root)?;
    let mut test_rows = Vec::new();
    for test in selected {
        check_invariant_ref(test, &invariants)?;
        let presence = listing.presence(&test.krate, &test.full_name());
        test_rows.push(row(test, presence.label())?);
    }

    let mut invariant_rows = Vec::new();
    for invariant in invariants.iter().filter(|i| {
        applies_to_dir(i, &rel_dir)
            && matches_topic(&needle, &[i.id.as_str(), i.description.as_str()])
    }) {
        invariant_rows.push(invariant_row(invariant)?);
    }

    if test_rows.is_empty() && invariant_rows.is_empty() {
        return Err(Failure::gate(format!(
            "no invariants or required tests for crate {krate} matching topic {topic:?}"
        )));
    }
    Ok(ok_map(vec![
        ("crate", key(krate)),
        ("dir", key(&rel_dir)),
        ("topic", key(topic)),
        ("invariants", Value::Sequence(invariant_rows)),
        ("tests", Value::Sequence(test_rows)),
    ]))
}

/// Repository-relative directory (e.g. `crates/vb_core`) of the package whose
/// `[package].name` is `krate`. Zero or several matching manifests fail.
fn resolve_package_dir(root: &str, krate: &str) -> Result<String, Failure> {
    let crates_dir = Path::new(root).join("crates");
    let entries = fs::read_dir(&crates_dir)
        .map_err(|e| Failure::gate(format!("cannot read {}: {e}", crates_dir.display())))?;
    let mut matches = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| Failure::gate(format!("crates dir entry: {e}")))?;
        let manifest = entry.path().join("Cargo.toml");
        if !manifest.is_file() {
            continue;
        }
        let text = fs::read_to_string(&manifest)
            .map_err(|e| Failure::gate(format!("cannot read {}: {e}", manifest.display())))?;
        let parsed: toml::Table = text
            .parse()
            .map_err(|e| Failure::gate(format!("cannot parse {}: {e}", manifest.display())))?;
        let name = parsed
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(toml::Value::as_str);
        if name == Some(krate) {
            matches.push(format!("crates/{}", entry.file_name().to_string_lossy()));
        }
    }
    match matches.as_slice() {
        [only] => Ok(only.clone()),
        [] => Err(Failure::gate(format!(
            "no crate with package name {krate} under crates/"
        ))),
        many => Err(Failure::gate(format!(
            "{} crates claim package name {krate}",
            many.len()
        ))),
    }
}

/// A pattern covers the package when, after dropping a trailing `*`/`/`, it
/// equals the package directory or lies beneath it.
fn applies_to_dir(invariant: &Invariant, rel_dir: &str) -> bool {
    let prefix = format!("{rel_dir}/");
    invariant.applies_to.iter().any(|pattern| {
        let base = pattern.trim_end_matches('*').trim_end_matches('/');
        base == rel_dir || base.starts_with(prefix.as_str())
    })
}

fn matches_topic(needle: &str, fields: &[&str]) -> bool {
    fields
        .iter()
        .any(|field| field.to_lowercase().contains(needle))
}

fn invariant_row(invariant: &Invariant) -> Result<Value, Failure> {
    serde_yaml::to_value(invariant)
        .map_err(|e| Failure::gate(format!("serialize invariant {}: {e}", invariant.id)))
}
