//! Accepted artifacts name the rules that verified them. These tests keep that name
//! stable across releases and make every change to the verifier a decision.

use super::*;
use crate::executor::issuance_test_support as fixture;
use std::path::{Path, PathBuf};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Stamped by every binary built from 68f2b6d63, which hashed its own source text.
const RELEASED_RULES: &str = "ce809c2c9b4fbb97ea064e3147501c2b964f738e6f9df56d1a29c8a147f56305";

/// Update this after an edit that leaves every verification rule as it was. If a rule
/// changed, give `VERIFIER_RULES` a new value too and list the old one as historical.
const REVIEWED_SOURCE: &str = "8099fb81b6ea909e3572ac582f5086d83a6ec9c9b1f3cb1a2d4d7d4a900a1981";

fn sources(directory: &Path, found: &mut Vec<PathBuf>) -> TestResult {
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.contains("test") {
            continue;
        }
        if path.is_dir() {
            sources(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    Ok(())
}

fn reviewed_source() -> Result<String, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = vec![root.join("src/admission/verification.rs")];
    for directory in [
        "src/admission/verification",
        "../vb_core/src/workflow",
        "../vb_validate/src/gates",
    ] {
        sources(&root.join(directory), &mut found)?;
    }
    found.sort();
    let mut hasher = blake3::Hasher::new();
    for path in &found {
        hasher.update(&std::fs::read(path)?);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

#[test]
fn artifacts_of_the_released_binary_are_still_accepted() -> TestResult {
    check_assert_eq!(
        blake3::Hash::from_bytes(VERIFIER_RULES).to_hex().as_str(),
        RELEASED_RULES
    );
    let workflow = fixture::minimal_workflow()?;
    let artifact = prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    check_assert_eq!(
        verify_accepted_artifact_for_policy(&artifact, RuntimePolicy::Strict)?,
        workflow
    );
    Ok(())
}

#[test]
fn a_verifier_change_is_reviewed_for_changed_rules() -> TestResult {
    check_assert_eq!(reviewed_source()?, REVIEWED_SOURCE);
    Ok(())
}
