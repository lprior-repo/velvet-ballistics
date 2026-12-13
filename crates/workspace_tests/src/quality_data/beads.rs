//! `ai-plan`: traceability between a bead's contract clauses and its test plan.
//! Reads `.beads/<bead>/contract.md` and `.beads/<bead>/test-plan.md`. Every
//! contract clause must be referenced by the plan, every plan reference must
//! be a defined clause, and every `invariants.yaml#<id>` reference must exist.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use regex::Regex;
use serde_yaml::Value;

use super::{Failure, count, key, ok_map, registry};

const CLAUSE_DEF: &str = r"(?m)^\s*-\s+((?:PRE|POST|INV)-\d{3}):";
const CLAUSE_REF: &str = r"\b((?:PRE|POST|INV)-\d{3})\b";
const INVARIANT_REF: &str = r"invariants\.yaml#([A-Za-z0-9_-]+)";

pub(crate) fn run_plan(root: &str, bead: &str) -> Result<Value, Failure> {
    let dir = Path::new(root).join(".beads").join(bead);
    let contract = read_file(&dir.join("contract.md"))?;
    let plan = read_file(&dir.join("test-plan.md"))?;

    let defined = capture_set(CLAUSE_DEF, &contract)?;
    if defined.is_empty() {
        return Err(Failure::gate(format!(
            "contract for {bead} defines no PRE/POST/INV clauses"
        )));
    }
    let referenced = capture_set(CLAUSE_REF, &plan)?;
    let invariant_refs = capture_set(INVARIANT_REF, &plan)?;
    let known: BTreeSet<String> = registry::load_invariants(root)?
        .into_iter()
        .map(|invariant| invariant.id)
        .collect();

    let mut problems = Vec::new();
    for clause in referenced.difference(&defined) {
        problems.push(format!("test-plan references undefined clause {clause}"));
    }
    for clause in defined.difference(&referenced) {
        problems.push(format!(
            "contract clause {clause} has no test-plan reference"
        ));
    }
    for id in invariant_refs.difference(&known) {
        problems.push(format!("test-plan references unknown invariant {id}"));
    }
    if !problems.is_empty() {
        return Err(Failure::gate(format!(
            "{bead} traceability: {}",
            problems.join("; ")
        )));
    }
    Ok(ok_map(vec![
        ("bead", key(bead)),
        ("clauses", count(defined.len())),
        ("invariant_refs", count(invariant_refs.len())),
    ]))
}

pub(crate) fn read_file(path: &Path) -> Result<String, Failure> {
    fs::read_to_string(path)
        .map_err(|e| Failure::gate(format!("cannot read {}: {e}", path.display())))
}

fn capture_set(pattern: &str, text: &str) -> Result<BTreeSet<String>, Failure> {
    let re =
        Regex::new(pattern).map_err(|e| Failure::gate(format!("bad pattern {pattern}: {e}")))?;
    Ok(re
        .captures_iter(text)
        .filter_map(|caps| caps.get(1).map(|m| m.as_str().to_owned()))
        .collect())
}
