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
const REVIEWED_SOURCE: &str = "5c04a88c3d228210591caf1e30b72e190b011ba80a261b588df5bd22abe89c22";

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
        "../vb_core/src/action",
        "../vb_core/src/workflow",
        "../vb_validate/src/gates",
        "../vb_validate/src/shared",
    ] {
        sources(&root.join(directory), &mut found)?;
    }
    found.extend([
        root.join("src/admission.rs"),
        root.join("../vb_core/src/action.rs"),
        root.join("../vb_validate/src/shared.rs"),
    ]);
    found.sort();
    let mut hasher = blake3::Hasher::new();
    for path in &found {
        hasher.update(&std::fs::read(path)?);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

#[test]
fn artifacts_of_the_released_binary_are_still_accepted() -> TestResult {
    let workflow = fixture::minimal_workflow()?;
    let current = prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let released = WorkflowDigest::from_bytes(*blake3::Hash::from_hex(RELEASED_RULES)?.as_bytes());
    check_assert_ne!(released, verifier_digest());

    let mut artifact = current.clone();
    let ArtifactEvidence::Verified(evidence) = &mut artifact.verification.evidence else {
        return Err("a compiled artifact has verified evidence".into());
    };
    evidence.verifier_digest = released;
    evidence.ledger = obligation_ledger(
        evidence.policy_digest,
        released,
        effect_closure(&artifact.action_contracts, released)?,
    )?;
    crate::admission::bind_artifact_digest(&mut artifact)?;
    for held in [&current, &artifact] {
        check_assert_eq!(
            verify_accepted_artifact_for_policy(held, RuntimePolicy::Strict)?,
            workflow
        );
    }
    Ok(())
}

#[test]
fn a_verifier_change_is_reviewed_for_changed_rules() -> TestResult {
    check_assert_eq!(reviewed_source()?, REVIEWED_SOURCE);
    Ok(())
}

// b69c7ec1f prepared and verified both Strict artifacts from minimal_workflow().
// The second replaced Finish at step 1 with a terminal Nop before canonicalization.
#[test]
fn previous_rules_revalidate_retained_ir_without_upgrading_it() -> TestResult {
    let previous = WorkflowDigest::from_bytes(
        *blake3::Hash::from_hex(
            "4eda7dfef2471034f210dbeb4d93dc8a8429591477533ba0ecb982eb624f5ea3",
        )?
        .as_bytes(),
    );
    let valid = include_bytes!("tests/b69c7ec1f-valid.postcard");
    let nop = include_bytes!("tests/b69c7ec1f-nop.postcard");
    for (bytes, finishable) in [(valid.as_slice(), true), (nop.as_slice(), false)] {
        let artifact: AcceptedArtifact = postcard::from_bytes(bytes)?;
        let ArtifactEvidence::Verified(evidence) = &artifact.verification.evidence else {
            return Err("historical fixture lacks evidence".into());
        };
        check_assert_eq!(evidence.verifier_digest, previous);
        check_assert_eq!(accepted_artifact_digest(&artifact)?, artifact.digest);
        let result = verify_accepted_artifact_for_policy(&artifact, RuntimePolicy::Strict);
        if finishable {
            check_assert_eq!(result?, fixture::minimal_workflow()?);
        } else {
            check_condition!(matches!(result, Err(JournalError::WorkflowReconstruction(
                vb_core::WorkflowError::UnfinishableNode { step }
            )) if step == vb_core::StepIdx::new(1)));
        }
        check_assert_eq!(postcard::to_allocvec(&artifact)?.as_slice(), bytes);
    }
    check_assert_ne!(previous, verifier_digest());
    Ok(())
}

#[test]
fn finishability_has_a_distinct_stable_identity() -> TestResult {
    check_assert_eq!(
        verifier_digest(),
        digest(b"velvet-ballistics/verifier-rules/schema-3/finishability-v1")
    );
    Ok(())
}
