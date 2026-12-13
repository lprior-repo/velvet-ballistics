//! Typed loaders for `contracts/tests.yaml` (required-test registry) and
//! `contracts/invariants.yaml` (mechanical invariants). Both fail closed:
//! a missing file, an unknown entry field, or a malformed record is an error.
//! Record shape follows MASTER §77.7; there are no evidence or binary fields.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Failure;

const TESTS_PATH: &str = "contracts/tests.yaml";
const INVARIANTS_PATH: &str = "contracts/invariants.yaml";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestEntry {
    /// Leaf function name. The runnable path is `module::name`.
    pub(crate) name: String,
    /// Package name (`[package].name`), not the directory name.
    #[serde(rename = "crate")]
    pub(crate) krate: String,
    pub(crate) module: String,
    pub(crate) phase: u32,
    /// Invariant id from `contracts/invariants.yaml`, or a contract clause id.
    pub(crate) invariant: String,
    #[serde(default)]
    pub(crate) required_error: Option<String>,
}

impl TestEntry {
    /// The path nextest lists for this test: `module::name`.
    pub(crate) fn full_name(&self) -> String {
        format!("{}::{}", self.module, self.name)
    }
}

#[derive(Debug, Deserialize)]
struct TestsFile {
    tests: Vec<TestEntry>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct Invariant {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) applies_to: Vec<String>,
    #[serde(default)]
    pub(crate) forbidden: Vec<String>,
    #[serde(default)]
    pub(crate) forbidden_macros: Vec<String>,
    #[serde(default)]
    pub(crate) forbidden_patterns: Vec<String>,
    #[serde(default)]
    pub(crate) description: String,
}

#[derive(Debug, Deserialize)]
struct InvariantsFile {
    invariants: Vec<Invariant>,
}

/// True for contract clause ids of the form `PRE-NNN`, `POST-NNN`, `INV-NNN`.
pub(crate) fn is_clause_id(text: &str) -> bool {
    let Some((prefix, digits)) = text.split_once('-') else {
        return false;
    };
    matches!(prefix, "PRE" | "POST" | "INV")
        && digits.len() == 3
        && digits.chars().all(|c| c.is_ascii_digit())
}

pub(crate) fn load_tests(root: &str) -> Result<Vec<TestEntry>, Failure> {
    let text = read_required(root, TESTS_PATH)?;
    let file: TestsFile =
        serde_yaml::from_str(&text).map_err(|e| Failure::gate(format!("{TESTS_PATH}: {e}")))?;
    validate_tests(&file.tests)?;
    Ok(file.tests)
}

pub(crate) fn load_invariants(root: &str) -> Result<Vec<Invariant>, Failure> {
    let text = read_required(root, INVARIANTS_PATH)?;
    let file: InvariantsFile = serde_yaml::from_str(&text)
        .map_err(|e| Failure::gate(format!("{INVARIANTS_PATH}: {e}")))?;
    if file.invariants.is_empty() {
        return Err(Failure::gate(format!(
            "{INVARIANTS_PATH} declares no invariants"
        )));
    }
    let mut seen = BTreeSet::new();
    for invariant in &file.invariants {
        if invariant.id.trim().is_empty() || !seen.insert(invariant.id.as_str()) {
            return Err(Failure::gate(format!(
                "invalid or duplicate invariant id: {}",
                invariant.id
            )));
        }
    }
    Ok(file.invariants)
}

fn read_required(root: &str, relative: &str) -> Result<String, Failure> {
    let path = Path::new(root).join(relative);
    fs::read_to_string(&path)
        .map_err(|e| Failure::gate(format!("cannot read {}: {e}", path.display())))
}

/// Every record needs a crate, a module, a leaf name without `::`, and an
/// invariant. Runnable existence is decided by `nextest::Listing`.
fn validate_tests(tests: &[TestEntry]) -> Result<(), Failure> {
    if tests.is_empty() {
        return Err(Failure::gate(format!("{TESTS_PATH} declares no tests")));
    }
    let mut seen = BTreeSet::new();
    for test in tests {
        let complete = !test.krate.trim().is_empty()
            && !test.module.trim().is_empty()
            && !test.name.trim().is_empty()
            && !test.name.contains("::")
            && !test.invariant.trim().is_empty();
        if !complete {
            return Err(Failure::gate(format!(
                "incomplete test record: {} {}",
                test.krate, test.name
            )));
        }
        if !seen.insert((test.krate.as_str(), test.full_name())) {
            return Err(Failure::gate(format!(
                "duplicate test record: {} {}",
                test.krate,
                test.full_name()
            )));
        }
    }
    Ok(())
}
