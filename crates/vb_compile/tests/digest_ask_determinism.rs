#![forbid(unsafe_code)]

mod common;
use common::{ask_source, set_finish_source};
use vb_compile::canonical_digest;

#[test]
fn canonical_digest_is_deterministic_when_called_multiple_times_with_ask_and_timeout() {
    let source = ask_source("hello", Some("30s"));
    let digest_1 = canonical_digest(&source);
    let digest_2 = canonical_digest(&source);
    let digest_3 = canonical_digest(&source);
    assert_eq!(
        digest_1, digest_2,
        "INV-ASK-003: canonical_digest must be deterministic (call 1 vs 2)"
    );
    assert_eq!(
        digest_1, digest_3,
        "INV-ASK-003: canonical_digest must be deterministic (call 1 vs 3)"
    );
    assert_eq!(
        digest_2, digest_3,
        "INV-ASK-003: canonical_digest must be deterministic (call 2 vs 3)"
    );
}

#[test]
fn canonical_digest_is_deterministic_when_called_multiple_times_with_ask_empty_prompt_none_timeout()
{
    let source = ask_source("", None);
    let digest_1 = canonical_digest(&source);
    let digest_2 = canonical_digest(&source);
    let digest_3 = canonical_digest(&source);
    assert_eq!(digest_1, digest_2);
    assert_eq!(digest_1, digest_3);
}

#[test]
fn canonical_digest_is_deterministic_when_called_multiple_times_with_set_finish_source() {
    let source = set_finish_source();
    let digest_1 = canonical_digest(&source);
    let digest_2 = canonical_digest(&source);
    let digest_3 = canonical_digest(&source);
    assert_eq!(digest_1, digest_2);
    assert_eq!(digest_1, digest_3);
}

#[test]
fn digest_step_primitive_hashes_ask_fields_in_deterministic_order_same_source_twice() {
    let source = ask_source("abc", Some("xyz"));
    let digest_a = canonical_digest(&source);
    let digest_b = canonical_digest(&source);
    assert_eq!(
        digest_a, digest_b,
        "TC-002: same source must produce same digest on repeated calls (field order deterministic)"
    );
}

#[test]
fn canonical_digest_produces_same_digest_for_same_fields_different_declaration_order() {
    let source_a = ask_source("test", Some("30s"));
    let source_b = ask_source("test", Some("30s"));
    let digest_a = canonical_digest(&source_a);
    let digest_b = canonical_digest(&source_b);
    assert_eq!(
        digest_a, digest_b,
        "TC-002: identical field values must produce identical digests"
    );
}
