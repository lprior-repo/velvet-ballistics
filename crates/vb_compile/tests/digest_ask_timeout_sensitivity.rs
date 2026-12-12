#![forbid(unsafe_code)]

mod common;
use common::ask_source;
use vb_compile::canonical_digest;

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_timeout_none_vs_some() {
    let source_a = ask_source("prompt", None);
    let source_b = ask_source("prompt", Some("30s"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "INV-ASK-002: None vs Some(30s) timeout must produce distinct digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_timeout_two_different_some_values() {
    let source_a = ask_source("prompt", Some("10s"));
    let source_b = ask_source("prompt", Some("30s"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "INV-ASK-002: different timeout values (10s vs 30s) must produce distinct digests"
    );
}

#[test]
fn canonical_digest_produces_identical_digests_when_ask_timeout_same_value() {
    let source_a = ask_source("prompt", Some("30s"));
    let source_b = ask_source("prompt", Some("30s"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_eq!(
        digest_a, digest_b,
        "Identical timeout values must produce identical digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_ask_timeout_special_chars() {
    let source_a = ask_source("prompt", Some("10s"));
    let source_b = ask_source("prompt", Some("10\ns"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "Timeout values with different special characters must produce distinct digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_timeout_none_vs_some_empty() {
    let source_a = ask_source("prompt", None);
    let source_b = ask_source("prompt", Some(""));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "INV-ASK-005: None vs Some(\"\") timeout must produce distinct digests"
    );
}

#[test]
fn canonical_digest_produces_distinct_digests_when_timeout_some_empty_vs_some_value() {
    let source_a = ask_source("prompt", Some(""));
    let source_b = ask_source("prompt", Some("30s"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_ne!(
        digest_a, digest_b,
        "Some(\"\") vs Some(30s) timeout must produce distinct digests"
    );
}
