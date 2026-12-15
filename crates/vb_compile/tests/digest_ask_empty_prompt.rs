#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

mod common;
use common::ask_source;
use vb_compile::canonical_digest;

#[test]
fn canonical_digest_produces_distinct_digest_when_ask_prompt_is_empty_vs_nonempty()
-> Result<(), String> {
    let source_a = ask_source("", None);
    let source_b = ask_source("hello", None);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "INV-ASK-004: empty prompt must produce distinct digest from non-empty prompt"
    );
    Ok(())
}

#[test]
fn canonical_digest_returns_valid_hash_when_ask_prompt_is_empty() -> Result<(), String> {
    let source = ask_source("", None);
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    let bytes = digest.as_bytes();
    check_assert_eq!(
        bytes.len(),
        32,
        "POST-004: empty prompt must produce valid 32-byte digest"
    );
    let all_zero = bytes.iter().all(|b| *b == 0);
    check_condition!(
        !all_zero,
        "POST-004: empty prompt must not produce all-zero digest"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_identical_digests_when_both_prompts_are_empty() -> Result<(), String> {
    let source_a = ask_source("", None);
    let source_b = ask_source("", None);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest_a,
        digest_b,
        "Two sources with empty prompts must produce identical digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_empty_prompt_distinct_from_single_char() -> Result<(), String> {
    let source_a = ask_source("", None);
    let source_b = ask_source("x", None);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "Empty prompt must produce distinct digest from single-character prompt"
    );
    Ok(())
}
