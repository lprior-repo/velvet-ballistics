#![forbid(unsafe_code)]

mod common;
use common::ask_source;
use vb_compile::canonical_digest;

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_prompt_differs_simple() {
    let source_a = ask_source("hello", Some("30s"));
    let source_b = ask_source("world", Some("30s"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "INV-ASK-001: different prompts (hello vs world) must produce distinct digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_prompt_one_empty_one_nonempty() {
    let source_a = ask_source("", Some("30s"));
    let source_b = ask_source("hello", Some("30s"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "INV-ASK-004: empty prompt must produce distinct digest from non-empty prompt"
    );
}

#[test]
fn canonical_digest_produces_identical_digests_when_ask_prompts_match() {
    let source_a = ask_source("same", None);
    let source_b = ask_source("same", None);
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_eq!(
        digest_a, digest_b,
        "Identical prompts must produce identical digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_prompt_has_special_chars() {
    let source_a = ask_source("hello\nworld", None);
    let source_b = ask_source("hello\tworld", None);
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "Prompts with different special characters must produce distinct digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_prompt_has_unicode() {
    let source_a = ask_source("hello", None);
    let source_b = ask_source("hellö", None);
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "Prompts with different Unicode characters must produce distinct digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_prompt_very_long() {
    let long_prompt_a = "a".repeat(2048);
    let long_prompt_b = "b".repeat(2048);
    let source_a = ask_source(&long_prompt_a, None);
    let source_b = ask_source(&long_prompt_b, None);
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "Long prompts (>1KB) must produce distinct digests when content differs"
    );
}
