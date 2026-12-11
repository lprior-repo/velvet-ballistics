#![forbid(unsafe_code)]
//! Profile module tests.

use super::super::yaml_error::YamlError;
use super::super::yaml_limits::YamlLimits;
use super::*;

fn assertion_failed(_message: std::fmt::Arguments<'_>) -> bool {
    false
}

macro_rules! fail_assert {
    ($($arg:tt)*) => {
        assert!(assertion_failed(format_args!($($arg)*)), $($arg)*)
    };
}

#[test]
fn empty_source_rejected() {
    let result = validate_yaml_profile("");
    assert!(matches!(result, Err(YamlError::EmptySource)));
}

#[test]
fn contentless_documents_rejected_as_empty_source() {
    for text in ["---\n...\n", "---\n", "~\n", "null\n", "Null\n", "NULL\n"] {
        let result = validate_yaml_profile(text);
        assert!(
            matches!(result, Err(YamlError::EmptySource)),
            "expected EmptySource for {text:?}, got {result:?}"
        );
    }
}

#[test]
fn nested_nulls_remain_legitimate_values() {
    for text in ["a: ~\n", "a: null\n", "a: \n", "[~, 1]\n"] {
        let result = validate_yaml_profile(text);
        assert_eq!(result, Ok(()), "nested null must stay valid: {text:?}");
    }
}

#[test]
fn non_null_root_scalar_still_counts_as_content() {
    // A scalar root is not workflow content for the AST, but the profile
    // content gate only excludes null roots; anything else is unchanged.
    assert_eq!(validate_yaml_profile("hello\n"), Ok(()));
}

#[test]
fn nested_container_counts_do_not_bubble_into_parent_limits() {
    // vb-3e653: every container is under its own limit; the nested map's
    // entries must not inflate the root map's count.
    let mut yaml = String::from("---\n");
    for i in 0..25 {
        yaml.push_str(&format!("k{i}: v\n"));
    }
    yaml.push_str("big:\n");
    for i in 0..1000 {
        yaml.push_str(&format!("  n{i}: v\n"));
    }
    assert_eq!(validate_yaml_profile(&yaml), Ok(()));
}

#[test]
fn sequence_limit_counts_mapping_items() {
    // vb-x4azz: non-scalar sequence items count toward the length limit.
    let mut yaml = String::from("items:\n");
    for i in 0..10_000 {
        yaml.push_str(&format!("  - k{i}: v\n"));
    }
    assert_eq!(validate_yaml_profile(&yaml), Ok(()));
    yaml.push_str("  - k10000: v\n");
    let result = validate_yaml_profile(&yaml);
    assert!(
        matches!(
            result,
            Err(YamlError::SequenceTooLong {
                len: 10_001,
                max: 10_000
            })
        ),
        "expected SequenceTooLong, got {result:?}"
    );
}

#[test]
fn alias_keys_rejected_before_duplicate_tracking() {
    // vb-l5we4: alias uses are always rejected ahead of duplicate-key
    // tracking (undefined anchors fail at parse; defined anchors fail the
    // anchor/alias/merge gate), so the tracker's alias blindness is
    // unreachable through validation.
    let result = validate_yaml_profile("a: &x 1\nb: *x\n");
    assert_eq!(result, Err(YamlError::AnchorAliasMerge));
    let result = validate_yaml_profile("? *a : 1\n? *a : 2\n");
    assert!(
        matches!(result, Err(YamlError::ParseError { .. })),
        "undefined anchor must fail at parse, got {result:?}"
    );
}

#[test]
fn explicit_complex_keys_rejected_before_duplicate_check() {
    // vb-rqu7r: the first complex key already fails, so a duplicated
    // complex key can never silently override.
    let result = validate_yaml_profile("? [a]\n: 1\n? [a]\n: 2\n");
    assert!(
        matches!(
            result,
            Err(YamlError::FieldShape { field, .. }) if field == "mapping key"
        ),
        "expected mapping-key FieldShape, got {result:?}"
    );
}

#[test]
fn single_document_accepted() {
    let result = validate_yaml_profile("a: 1\n");
    assert_eq!(result, Ok(()));
}

#[test]
fn multiple_documents_rejected() {
    let yaml = "---\na: 1\n---\nb: 2\n";
    let result = validate_yaml_profile(yaml);
    assert!(matches!(result, Err(YamlError::MultipleDocuments { .. })));
}

#[test]
fn anchor_rejected() {
    let yaml = "a: &anchor value\nb: *anchor\n";
    let result = validate_yaml_profile(yaml);
    assert!(matches!(result, Err(YamlError::AnchorAliasMerge)));
}

#[test]
fn ambiguous_yes_rejected() {
    let result = validate_yaml_profile("flag: yes\n");
    assert!(matches!(result, Err(YamlError::AmbiguousScalar { .. })));
}

#[test]
fn quoted_yes_accepted() {
    let yaml = "flag: 'yes'\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Ok(()));
}

#[test]
fn true_false_accepted() {
    let yaml = "flag: true\nother: false\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Ok(()));
}

#[test]
fn reject_duplicate_keys_finds_dup() {
    let keys = vec!["a", "b", "a"];
    let result = reject_duplicate_keys(&keys);
    assert!(matches!(result, Err(YamlError::DuplicateKey { key }) if key.as_ref() == "a"));
}

#[test]
fn strict_profile_rejects_duplicate_top_level_key() {
    let yaml = "version: velvet-ballistics/v1\nname: first\nname: second\nwhen:\n  manual: {}\nsteps: []\n";
    let result = validate_yaml_profile(yaml);
    assert!(matches!(result, Err(YamlError::DuplicateKeyAt { key, .. }) if key.as_ref() == "name"));
}

#[test]
fn strict_profile_rejects_duplicate_nested_key() {
    let yaml = "version: velvet-ballistics/v1\nname: wf\nwhen:\n  ipc:\n    name: a\n    name: b\nsteps: []\n";
    let result = validate_yaml_profile(yaml);
    assert!(matches!(result, Err(YamlError::DuplicateKeyAt { key, .. }) if key.as_ref() == "name"));
}

#[test]
fn reject_duplicate_keys_allows_unique() {
    let keys = vec!["a", "b", "c"];
    assert_eq!(reject_duplicate_keys(&keys), Ok(()));
}

#[test]
fn depth_limit_enforced() {
    let mut yaml = String::from("a:\n");
    for i in 0..70 {
        let indent = "  ".repeat(i);
        yaml.push_str(&format!("{indent}b:\n"));
    }
    let limits = YamlLimits {
        max_depth: 10,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&yaml, &limits);
    assert!(matches!(result, Err(YamlError::NestingTooDeep { .. })));
}

#[test]
fn source_too_large_rejected() {
    let big = "x".repeat(2_000_000);
    let limits = YamlLimits {
        max_source_bytes: 1_000_000,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&big, &limits);
    assert!(matches!(result, Err(YamlError::SourceTooLarge { .. })));
}

#[test]
fn scalar_too_long_rejected() {
    let long_scalar = "x".repeat(100);
    let yaml = format!("key: \"{long_scalar}\"\n");
    let limits = YamlLimits {
        max_scalar_bytes: 50,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&yaml, &limits);
    assert!(matches!(result, Err(YamlError::ScalarTooLong { .. })));
}

// -----------------------------------------------------------------------
// Profile exact-assertion tests
// -----------------------------------------------------------------------

#[test]
fn empty_source_returns_empty_source_error() {
    let result = validate_yaml_profile("");
    assert_eq!(result, Err(YamlError::EmptySource));
}

#[test]
fn single_document_accepted_exact() {
    let yaml = "a: 1\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Ok(()));
}

#[test]
fn multiple_documents_returns_exact_count() {
    let yaml = "---\na: 1\n---\nb: 2\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Err(YamlError::MultipleDocuments { count: 2 }));
}

#[test]
fn anchor_rejected_exact() {
    let yaml = "a: &anc value\nb: *anc\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Err(YamlError::AnchorAliasMerge));
}

#[test]
fn ambiguous_yes_rejected_exact() {
    let yaml = "flag: yes\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(
        result,
        Err(YamlError::AmbiguousScalar {
            scalar: "yes".into()
        })
    );
}

#[test]
fn ambiguous_no_rejected_exact() {
    let yaml = "flag: no\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(
        result,
        Err(YamlError::AmbiguousScalar {
            scalar: "no".into()
        })
    );
}

#[test]
fn ambiguous_on_rejected_exact() {
    let yaml = "flag: on\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(
        result,
        Err(YamlError::AmbiguousScalar {
            scalar: "on".into()
        })
    );
}

#[test]
fn ambiguous_off_rejected_exact() {
    let yaml = "flag: off\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(
        result,
        Err(YamlError::AmbiguousScalar {
            scalar: "off".into()
        })
    );
}

#[test]
fn quoted_yes_accepted_exact() {
    let yaml = "flag: 'yes'\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Ok(()));
}

#[test]
fn true_false_accepted_exact() {
    let yaml = "flag: true\nother: false\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Ok(()));
}

#[test]
fn depth_limit_exact_values() {
    let mut yaml = String::from("a:\n");
    for i in 0..15 {
        let indent = "  ".repeat(i);
        yaml.push_str(&format!("{indent}b:\n"));
    }
    let limits = YamlLimits {
        max_depth: 10,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&yaml, &limits);
    match result {
        Err(YamlError::NestingTooDeep { depth, max }) => {
            assert!(depth > 10);
            assert_eq!(max, 10);
        }
        other => fail_assert!("expected NestingTooDeep, got {other:?}"),
    }
}

#[test]
fn source_too_large_exact_values() {
    let big = "x".repeat(200);
    let limits = YamlLimits {
        max_source_bytes: 100,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&big, &limits);
    assert_eq!(
        result,
        Err(YamlError::SourceTooLarge {
            size: 200,
            max: 100
        })
    );
}

#[test]
fn scalar_too_long_exact_values() {
    let long_scalar = "x".repeat(100);
    let yaml = format!("key: \"{long_scalar}\"\n");
    let limits = YamlLimits {
        max_scalar_bytes: 50,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&yaml, &limits);
    match result {
        Err(YamlError::ScalarTooLong { len, max }) => {
            assert!(len > 50);
            assert_eq!(max, 50);
        }
        other => fail_assert!("expected ScalarTooLong, got {other:?}"),
    }
}

#[test]
fn node_limit_exceeded_exact_values() {
    let mut yaml = String::from("root:\n");
    for i in 0..20 {
        yaml.push_str(&format!("  key{i}: val{i}\n"));
    }
    let limits = YamlLimits {
        max_nodes: 5,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&yaml, &limits);
    match result {
        Err(YamlError::NodeLimitExceeded { count, max }) => {
            assert!(count > 5);
            assert_eq!(max, 5);
        }
        other => fail_assert!("expected NodeLimitExceeded, got {other:?}"),
    }
}

#[test]
fn reject_duplicate_keys_returns_exact_key() {
    let keys = vec!["a", "b", "a"];
    let result = reject_duplicate_keys(&keys);
    assert_eq!(result, Err(YamlError::DuplicateKey { key: "a".into() }));
}

#[test]
fn reject_duplicate_keys_allows_unique_exact() {
    let keys = vec!["a", "b", "c"];
    let result = reject_duplicate_keys(&keys);
    assert_eq!(result, Ok(()));
}

#[test]
fn reject_forbidden_features_rejects_custom_tag() {
    let yaml = "key: !mytag value\n";
    let Ok(events) = crate::yaml_events::collect_events(yaml) else {
        fail_assert!("collect_events failed");
        return;
    };
    let result = reject_forbidden_features(&events);
    match result {
        Err(YamlError::CustomTag { tag }) => {
            assert!(tag.contains("mytag"), "expected 'mytag' in tag, got: {tag}");
        }
        other => fail_assert!("expected CustomTag, got {other:?}"),
    }
}

#[test]
fn reject_forbidden_features_allows_core_tags() {
    let yaml = "key: value\n";
    let Ok(events) = crate::yaml_events::collect_events(yaml) else {
        fail_assert!("collect_events failed");
        return;
    };
    let result = reject_forbidden_features(&events);
    assert_eq!(result, Ok(()));
}

#[test]
fn reject_anchors_aliases_merges_rejects_anchor() {
    let yaml = "a: &anc value\n";
    let Ok(events) = crate::yaml_events::collect_events(yaml) else {
        fail_assert!("collect_events failed");
        return;
    };
    let result = reject_anchors_aliases_merges(&events);
    assert_eq!(result, Err(YamlError::AnchorAliasMerge));
}

#[test]
fn reject_anchors_aliases_merges_allows_clean_yaml() {
    let yaml = "a: 1\n";
    let Ok(events) = crate::yaml_events::collect_events(yaml) else {
        fail_assert!("collect_events failed");
        return;
    };
    let result = reject_anchors_aliases_merges(&events);
    assert_eq!(result, Ok(()));
}

#[test]
fn reject_multiple_documents_rejects_two_docs() {
    let yaml = "---\na: 1\n---\nb: 2\n";
    let Ok(events) = crate::yaml_events::collect_events(yaml) else {
        fail_assert!("collect_events failed");
        return;
    };
    let result = reject_multiple_documents(&events);
    assert_eq!(result, Err(YamlError::MultipleDocuments { count: 2 }));
}

#[test]
fn reject_multiple_documents_allows_single_doc() {
    let yaml = "a: 1\n";
    let Ok(events) = crate::yaml_events::collect_events(yaml) else {
        fail_assert!("collect_events failed");
        return;
    };
    let result = reject_multiple_documents(&events);
    assert_eq!(result, Ok(()));
}

#[test]
fn reject_yaml_1_1_ambiguous_rejects_yes_exact() {
    let scalars = vec!["yes"];
    let result = reject_yaml_1_1_ambiguous_scalars(&scalars);
    assert_eq!(
        result,
        Err(YamlError::AmbiguousScalar {
            scalar: "yes".into()
        })
    );
}

#[test]
fn reject_yaml_1_1_ambiguous_rejects_y_exact() {
    let scalars = vec!["y"];
    let result = reject_yaml_1_1_ambiguous_scalars(&scalars);
    assert_eq!(
        result,
        Err(YamlError::AmbiguousScalar { scalar: "y".into() })
    );
}

#[test]
fn reject_yaml_1_1_ambiguous_rejects_n_exact() {
    let scalars = vec!["n"];
    let result = reject_yaml_1_1_ambiguous_scalars(&scalars);
    assert_eq!(
        result,
        Err(YamlError::AmbiguousScalar { scalar: "n".into() })
    );
}

#[test]
fn reject_yaml_1_1_ambiguous_allows_true_exact() {
    let scalars = vec!["true"];
    let result = reject_yaml_1_1_ambiguous_scalars(&scalars);
    assert_eq!(result, Ok(()));
}

#[test]
fn duplicate_top_level_key_exact() {
    let yaml = "version: velvet-ballistics/v1\nname: first\nname: second\nwhen:\n  manual: {}\nsteps: []\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(
        result,
        Err(YamlError::DuplicateKeyAt {
            key: "name".into(),
            line: 3,
            column: 0
        })
    );
}

#[test]
fn duplicate_nested_key_exact() {
    let yaml = "version: velvet-ballistics/v1\nname: wf\nwhen:\n  ipc:\n    name: a\n    name: b\nsteps: []\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(
        result,
        Err(YamlError::DuplicateKeyAt {
            key: "name".into(),
            line: 6,
            column: 4
        })
    );
}

#[test]
fn check_source_size_allows_within_limit() {
    let text = "a: b\n";
    let result = check_source_size(text, 1_000);
    assert_eq!(result, Ok(()));
}

#[test]
fn check_source_size_rejects_over_limit_exact() {
    let text = "abcde";
    let result = check_source_size(text, 4);
    assert_eq!(result, Err(YamlError::SourceTooLarge { size: 5, max: 4 }));
}

#[test]
fn validate_accepts_nested_mapping() {
    let yaml = "a:\n  b: 1\n  c: 2\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_accepts_sequence() {
    let yaml = "items:\n  - a\n  - b\n";
    let result = validate_yaml_profile(yaml);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_rejects_whitespace_only() {
    let yaml = "   \n  \n";
    let result = validate_yaml_profile(yaml);
    assert!(matches!(result, Err(YamlError::EmptySource)));
}

#[test]
fn custom_tag_rejected_exact() {
    let yaml = "key: !custom value\n";
    let result = validate_yaml_profile(yaml);
    match result {
        Err(YamlError::CustomTag { tag }) => {
            assert!(
                tag.contains("custom"),
                "tag should contain 'custom', got: {tag}"
            );
        }
        other => fail_assert!("expected CustomTag, got {other:?}"),
    }
}

#[test]
fn unsupported_yaml_features_return_typed_diagnostics() {
    let yaml_custom_tag = "key: !custom value\n";
    let result_custom_tag = validate_yaml_profile(yaml_custom_tag);
    assert!(
        matches!(result_custom_tag, Err(YamlError::CustomTag { .. })),
        "custom tag should produce CustomTag error, got {result_custom_tag:?}"
    );

    let yaml_anchor = "a: &anchor\nb: *anchor\n";
    let result_anchor = validate_yaml_profile(yaml_anchor);
    assert!(
        matches!(result_anchor, Err(YamlError::AnchorAliasMerge)),
        "anchor/alias should produce AnchorAliasMerge error, got {result_anchor:?}"
    );

    let yaml_multi_doc = "---\na: 1\n---\nb: 2\n";
    let result_multi_doc = validate_yaml_profile(yaml_multi_doc);
    assert!(
        matches!(result_multi_doc, Err(YamlError::MultipleDocuments { .. })),
        "multi-doc YAML should produce MultipleDocuments error, got {result_multi_doc:?}"
    );
}

// ---------------------------------------------------------------------------
// Sequence and mapping length limit tests
// ---------------------------------------------------------------------------

/// Helper: build a YAML with a sequence containing `count` items as a real
/// YAML block sequence.
fn yaml_with_sequence_items(count: usize) -> String {
    let items: Vec<String> = (0..count).map(|i| format!("  - item{}\n", i)).collect();
    format!("items:\n{}", items.join(""))
}

/// Helper: build a YAML with a top-level mapping containing `count` entries.
fn yaml_with_mapping_entries(count: usize) -> String {
    let entries: Vec<String> = (0..count)
        .map(|i| format!("  key{}: value{}\n", i, i))
        .collect();
    format!("root:\n{}\n", entries.join(""))
}

#[test]
fn sequence_with_10_000_items_accepted() {
    // At the limit (10,000), sequence should be accepted
    let yaml = yaml_with_sequence_items(10_000);
    let result = validate_yaml_profile(&yaml);
    assert!(
        matches!(result, Ok(())),
        "sequence with exactly 10,000 items should be accepted, got {result:?}"
    );
}

#[test]
fn sequence_with_10_001_items_rejected() {
    // One over the limit (10,001) should be rejected with SequenceTooLong
    let yaml = yaml_with_sequence_items(10_001);
    let result = validate_yaml_profile(&yaml);
    assert!(
        matches!(result, Err(YamlError::SequenceTooLong { .. })),
        "sequence with 10,001 items should be rejected with SequenceTooLong, got {result:?}"
    );
}

#[test]
fn mapping_with_1024_entries_accepted() {
    // At the limit (1,024), mapping should be accepted
    let yaml = yaml_with_mapping_entries(1_024);
    let result = validate_yaml_profile(&yaml);
    assert!(
        matches!(result, Ok(())),
        "mapping with exactly 1,024 entries should be accepted, got {result:?}"
    );
}

#[test]
fn mapping_with_1025_entries_rejected() {
    // One over the limit (1,025) should be rejected with MappingTooLarge
    let yaml = yaml_with_mapping_entries(1_025);
    let result = validate_yaml_profile(&yaml);
    assert!(
        matches!(result, Err(YamlError::MappingTooLarge { .. })),
        "mapping with 1,025 entries should be rejected with MappingTooLarge, got {result:?}"
    );
}

// ---------------------------------------------------------------------------
// Core-tag duplicate-key normalization tests
// ---------------------------------------------------------------------------

#[test]
fn core_tag_duplicate_keys_rejected() {
    let cases = [
        ("!!str name: 1\nname: 2\n", "name"),
        ("name: 1\n!!str name: 2\n", "name"),
        ("!!str 1: a\n\"1\": b\n", "1"),
        ("!!int 1: a\n1: b\n", "1"),
        ("16: a\n!!int 0x10: b\n", "0x10"),
        ("1: a\n!!int +1: b\n", "+1"),
        ("!!bool true: a\ntrue: b\n", "true"),
        ("True: a\n!!bool TRUE: b\n", "TRUE"),
        ("false: a\n!!bool FALSE: b\n", "FALSE"),
        ("!!null ~: a\nnull: b\n", "null"),
        ("~: a\n!!null \"\": b\n", ""),
        ("!!float 1.5: a\n1.5: b\n", "1.5"),
        ("1.5: a\n!!float 1.50: b\n", "1.50"),
        ("!!float .inf: a\n.Inf: b\n", ".Inf"),
        ("!!float .nan: a\n.NaN: b\n", ".NaN"),
        ("0.0: a\n!!float -0.0: b\n", "-0.0"),
        ("inf: a\n!!str inf: b\n", "inf"),
    ];
    for (yaml, expected_key) in cases {
        let result = validate_yaml_profile(yaml);
        assert!(
            matches!(result, Err(YamlError::DuplicateKeyAt { ref key, .. }) if key.as_ref() == expected_key),
            "expected DuplicateKeyAt({expected_key:?}) for {yaml:?}, got {result:?}"
        );
    }
}

#[test]
fn core_tag_distinct_types_remain_allowed() {
    let cases = [
        "!!str 1: a\n1: b\n",
        "!!str true: a\ntrue: b\n",
        "!!str null: a\nnull: b\n",
        "!!str 1.5: a\n1.5: b\n",
        "!!float 1: a\n1: b\n",
    ];
    for yaml in cases {
        let result = validate_yaml_profile(yaml);
        assert_eq!(
            result,
            Ok(()),
            "distinct typed keys must remain valid: {yaml:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Audit regression tests: i64::MIN dupkeys, complex-key/alias limits, trigger path
// ---------------------------------------------------------------------------

#[test]
fn i64_min_duplicate_key_normalized_and_rejected() {
    let cases = [
        (
            "-9223372036854775808: a\n!!int -9223372036854775808: b\n",
            "-9223372036854775808",
        ),
        (
            "-9223372036854775808: a\n-09223372036854775808: b\n",
            "-09223372036854775808",
        ),
    ];
    for (yaml, expected_key) in cases {
        let result = validate_yaml_profile(yaml);
        assert!(
            matches!(
                result,
                Err(YamlError::DuplicateKeyAt { ref key, .. }) if key.as_ref() == expected_key
            ),
            "expected DuplicateKeyAt({expected_key:?}) for {yaml:?}, got {result:?}"
        );
    }
}

#[test]
fn complex_mapping_keys_enforce_mapping_entry_limit() {
    let mut yaml = String::from("{");
    for idx in 0..10_usize {
        if idx > 0 {
            yaml.push_str(", ");
        }
        yaml.push_str("[]: []");
    }
    yaml.push_str("}\n");

    let limits = YamlLimits {
        max_mapping_entries: 5,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&yaml, &limits);
    assert_eq!(result, Err(YamlError::MappingTooLarge { count: 6, max: 5 }));
}

#[test]
fn alias_sequence_enforces_sequence_len_limit() {
    let mut yaml = String::from("a: &x 1\nitems: [*x");
    for _ in 0..9_usize {
        yaml.push_str(", *x");
    }
    yaml.push_str("]\n");

    let limits = YamlLimits {
        max_sequence_len: 5,
        ..YamlLimits::default()
    };
    let result = validate_yaml_profile_with_limits(&yaml, &limits);
    assert_eq!(result, Err(YamlError::SequenceTooLong { len: 6, max: 5 }));
}

#[test]
fn schedule_trigger_non_mapping_reports_exact_field_path() {
    let yaml = "version: velvet-ballistics/v1\nname: test\nwhen:\n  schedule: \"*/5 * * * *\"\nsteps: []\n";
    let result = crate::parse_workflow_source(yaml);
    assert_eq!(
        result,
        Err(YamlError::FieldShape {
            field: "when.schedule",
            expected: "mapping",
        })
    );
}
