use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Failure;

const TESTS_PATH: &str = "contracts/tests.yaml";
const INVARIANTS_PATH: &str = "contracts/invariants.yaml";

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum EvidenceTarget {
    Binary,
    Suite,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TestEntry {
    pub(crate) evidence_target: EvidenceTarget,
    pub(crate) name: String,
    #[serde(rename = "crate")]
    pub(crate) krate: String,
    pub(crate) module: String,
    pub(crate) phase: u32,
    pub(crate) invariant: String,
    #[serde(default)]
    pub(crate) required_error: Option<String>,
}

impl TestEntry {
    pub(crate) fn full_name(&self) -> String {
        format!("{}::{}", self.module, self.name)
    }
}

#[derive(Debug, Deserialize)]
struct TestsFile {
    clauses: BTreeMap<String, String>,
    tests: Vec<TestEntry>,
    compile_contracts: BTreeMap<String, String>,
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
    validate_coverage(&file)?;
    Ok(file.tests)
}

fn validate_coverage(file: &TestsFile) -> Result<(), Failure> {
    let mut covered = BTreeSet::new();
    for test in &file.tests {
        if is_clause_id(&test.invariant) {
            if !file.clauses.contains_key(&test.invariant) {
                return Err(Failure::gate(format!(
                    "undeclared clause {}",
                    test.invariant
                )));
            }
            covered.insert(test.invariant.as_str());
        }
    }
    if file.compile_contracts.len() != 2
        || file.compile_contracts.get("INV-046").map(String::as_str) != Some("doc-test")
        || file.compile_contracts.get("INV-047").map(String::as_str)
            != Some("removed-with-vb_codegen")
    {
        return Err(Failure::gate(
            "invalid compile-fail contract coverage".to_owned(),
        ));
    }
    covered.extend(file.compile_contracts.keys().map(String::as_str));
    for number in 1..=47 {
        let id = format!("INV-{number:03}");
        if !file.clauses.contains_key(&id) || !covered.contains(id.as_str()) {
            return Err(Failure::gate(format!("missing required coverage for {id}")));
        }
    }
    for (id, description) in &file.clauses {
        if !covered.contains(id.as_str()) || description.trim().is_empty() {
            return Err(Failure::gate(format!("uncovered or empty clause {id}")));
        }
    }
    Ok(())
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
