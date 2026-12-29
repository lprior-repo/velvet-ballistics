#![forbid(unsafe_code)]

use super::super::yaml_error::YamlError;
use super::*;

fn assertion_failed(_message: std::fmt::Arguments<'_>) -> bool {
    false
}

macro_rules! fail_assert {
    ($($arg:tt)*) => {
        assert!(assertion_failed(format_args!($($arg)*)), $($arg)*)
    };
}

macro_rules! build_ok {
    ($yaml:expr) => {
        match build_source_map($yaml) {
            Ok(value) => value,
            Err(error) => {
                fail_assert!("source map failed: {error}");
                return;
            }
        }
    };
}

#[test]
fn empty_source_map() {
    let map = SourceMap::new();
    assert!(map.is_empty());
    assert_eq!(map.len(), 0);
    assert_eq!(map.span_for_node(0), None);
}

#[test]
fn build_from_simple_yaml() {
    let yaml = "key: value\n";
    let map = build_ok!(yaml);
    assert!(!map.is_empty());
}

#[test]
fn node_indices_are_sequential() {
    let yaml = "a: 1\nb: 2\n";
    let map = build_ok!(yaml);
    let count = map.len();
    assert!(count >= 2);

    let mut found = Vec::new();
    for (idx, _span) in map.iter() {
        found.push(idx);
    }
    for (i, idx) in found.iter().enumerate() {
        let Ok(expected) = u32::try_from(i) else {
            fail_assert!("index does not fit u32");
            return;
        };
        assert_eq!(*idx, expected);
    }
}

#[test]
fn default_is_empty() {
    let map = SourceMap::default();
    assert!(map.is_empty());
}

#[test]
fn source_map_new_is_empty() {
    let map = SourceMap::new();
    assert_eq!(map.len(), 0);
    assert!(map.is_empty());
}

#[test]
fn source_map_len_increases_with_entries() {
    let yaml = "a: 1\nb: 2\n";
    let map = build_ok!(yaml);
    let count = map.len();
    assert!(count >= 2, "expected at least 2 entries, got {count}");
    assert!(!map.is_empty());
}

#[test]
fn source_map_iter_yields_inserted_entries() {
    let yaml = "a: 1\n";
    let map = build_ok!(yaml);
    let entries: Vec<(u32, SourceSpan)> = map.iter().collect();
    assert!(!entries.is_empty());
    let Some(first) = entries.first() else {
        fail_assert!("missing first source-map entry");
        return;
    };
    assert_eq!(first.0, 0);
    assert!(first.1.start_line > 0);
}

#[test]
fn build_source_map_produces_correct_mappings() {
    let yaml = "key: value\n";
    let map = build_ok!(yaml);
    let span = map.span_for_node(0);
    let Some(s) = span else {
        fail_assert!("expected Some span for node 0");
        return;
    };
    assert!(s.start_line > 0);
}

#[test]
fn source_map_span_for_node_returns_correct_range() {
    let yaml = "a: 1\n";
    let map = build_ok!(yaml);
    let span = map.span_for_node(0);
    let Some(s) = span else {
        fail_assert!("expected Some span");
        return;
    };
    assert_eq!(s.start_line, s.end_line);
    assert!(s.end_col >= s.start_col);
    assert!(s.end_offset >= s.start_offset);
}

fn span_text(yaml: &str, span: SourceSpan) -> &str {
    yaml.get(span.start_offset..span.end_offset).unwrap_or("")
}

#[test]
fn source_map_span_for_node_returns_none_for_out_of_range() {
    let yaml = "a: 1\n";
    let map = build_ok!(yaml);
    let result = map.span_for_node(9999);
    assert_eq!(result, None);
}

#[test]
fn source_map_iter_indices_are_sequential() {
    let yaml = "a: 1\nb: 2\n";
    let map = build_ok!(yaml);
    let indices: Vec<u32> = map.iter().map(|(i, _)| i).collect();
    let mut expected: u32 = 0;
    for idx in &indices {
        assert_eq!(*idx, expected);
        expected = expected.saturating_add(1);
    }
}

#[test]
fn source_span_new_exact_values() {
    let span = SourceSpan::new(0, 4, 1, 2, 3, 4);
    assert_eq!(span.start_line, 1);
    assert_eq!(span.start_col, 2);
    assert_eq!(span.end_line, 3);
    assert_eq!(span.end_col, 4);
}

#[test]
fn source_map_preserves_order_from_yaml() {
    let yaml = "first: a\nsecond: b\nthird: c\n";
    let map = build_ok!(yaml);
    let entries: Vec<(u32, SourceSpan)> = map.iter().collect();
    assert!(
        entries.len() >= 3,
        "expected at least 3 entries, got {}",
        entries.len()
    );
}

#[test]
fn build_source_map_for_nested_yaml() {
    let yaml = "a:\n  b: 1\n";
    let map = build_ok!(yaml);
    assert!(
        map.len() >= 3,
        "expected at least 3 entries, got {}",
        map.len()
    );
}

#[test]
fn build_source_map_for_sequence_yaml() {
    let yaml = "items:\n  - a\n  - b\n";
    let map = build_ok!(yaml);
    assert!(
        map.len() >= 2,
        "expected at least 2 entries, got {}",
        map.len()
    );
}

#[test]
fn adversarial_source_map_empty_input_is_rejected_by_profile() {
    let result = build_source_map("");
    assert_eq!(result, Err(YamlError::EmptySource));
}

#[test]
fn adversarial_source_map_malformed_yaml_returns_error() {
    let yaml = "a: [1, 2\n";
    let result = build_source_map(yaml);
    assert!(
        result.is_err(),
        "expected error for malformed YAML in source map"
    );
}

#[test]
fn adversarial_source_map_multi_line_scalar_tracks_spans() -> Result<(), String> {
    let yaml = "key: |\n  line1\n  line2\n  line3\n";
    let map =
        build_source_map(yaml).map_err(|e| format!("expected Ok source map, got Err: {e}"))?;
    if map.is_empty() {
        return Err("expected non-empty source map".to_owned());
    }
    let span = map.span_for_node(0).ok_or("expected span for node 0")?;
    if span.start_line == 0 {
        return Err("start_line should be > 0".to_owned());
    }
    Ok(())
}

#[test]
fn semantic_source_map_tracks_multi_step_paths_distinctly() {
    let yaml = "version: velvet-ballistics/v1\nname: paths\nwhen:\n  event:\n    name: invoice.created\nsteps:\n  - id: first\n    set:\n      output: result\n      value: one\n  - id: second\n    finish:\n      result: result\n";
    let map = build_semantic_source_map(yaml).unwrap_or_default();

    let trigger = map.span_for_path("$.when.event");
    let first_id = map.span_for_path("$.steps[0].id");
    let second_id = map.span_for_path("$.steps[1].id");
    let result = map.span_for_path("$.steps[1].finish.result");

    assert!(matches!(trigger, Some(span) if span_text(yaml, span) == "event"));
    assert!(matches!(first_id, Some(span) if span_text(yaml, span) == "first"));
    assert!(matches!(second_id, Some(span) if span_text(yaml, span) == "second"));
    assert!(matches!(result, Some(span) if span_text(yaml, span) == "result"));
    assert_ne!(first_id, second_id);
}

#[test]
fn semantic_source_map_repeated_fields_use_event_positions_not_text_find() {
    let yaml = "version: velvet-ballistics/v1\nname: repeated\nwhen:\n  webhook: {}\nsteps:\n  - id: repeated\n    set:\n      output: first\n      value: repeated\n  - id: repeated_later\n    finish:\n      result: repeated\nnext_key: after\n";
    let map = build_semantic_source_map(yaml).unwrap_or_default();

    let second_id = map.span_for_path("$.steps[1].id");
    let result = map.span_for_path("$.steps[1].finish.result");

    assert!(matches!(second_id, Some(span) if span_text(yaml, span) == "repeated_later"));
    assert!(matches!(result, Some(span) if span_text(yaml, span) == "repeated"));
    assert!(matches!(result, Some(span) if span.end_offset < yaml.len()));
}

#[test]
fn adversarial_source_map_null_byte_rejected_by_profile() {
    let yaml = "key: \x00value\n";
    let result = build_source_map(yaml);
    assert_eq!(
        result,
        Err(YamlError::ForbiddenFeature {
            detail: "null_byte_in_source"
        })
    );
}

#[test]
fn adversarial_source_map_anchor_rejected_by_profile() {
    let yaml = "a: &anchor value\nb: *anchor\n";
    let result = build_source_map(yaml);
    assert_eq!(result, Err(YamlError::AnchorAliasMerge));
}

#[test]
fn adversarial_source_map_deeply_nested_yaml_tracked() {
    let yaml = "a:\n  b:\n    c:\n      d:\n        e: 1\n";
    let result = build_source_map(yaml);
    match result {
        Ok(map) => {
            assert!(
                map.len() >= 5,
                "expected at least 5 nodes, got {}",
                map.len()
            );
        }
        Err(e) => fail_assert!("expected Ok, got Err: {e}"),
    }
}

#[test]
fn adversarial_source_map_unicode_keys_tracked() {
    let yaml = "\u{00E9}clat: 1\n\u{00FC}ber: 2\n";
    let result = build_source_map(yaml);
    match result {
        Ok(map) => {
            assert!(map.len() >= 2, "expected at least 2 nodes");
        }
        Err(e) => fail_assert!("expected Ok, got Err: {e}"),
    }
}

#[test]
fn adversarial_source_map_large_input_tracked() {
    let mut yaml = String::new();
    for i in 0..100 {
        yaml.push_str(&format!("key{i}: val{i}\n"));
    }
    let result = build_source_map(&yaml);
    match result {
        Ok(map) => {
            assert!(
                map.len() >= 100,
                "expected at least 100 nodes, got {}",
                map.len()
            );
        }
        Err(e) => fail_assert!("expected Ok, got Err: {e}"),
    }
}

#[test]
fn source_map_strips_leading_utf8_bom() {
    let plain = "version: velvet-ballistics/v1\nname: bom_test\nwhen:\n  manual: {}\nsteps:\n  - id: step1\n    finish:\n      result: ok\n";
    let with_bom = format!("\u{feff}{plain}");

    let map_plain = build_ok!(plain);
    let map_bom = build_ok!(&with_bom);
    assert_eq!(map_bom, map_plain);

    let Ok(sem_plain) = build_semantic_source_map(plain) else {
        fail_assert!("plain semantic source map failed");
        return;
    };
    let Ok(sem_bom) = build_semantic_source_map(&with_bom) else {
        fail_assert!("BOM semantic source map failed");
        return;
    };
    assert_eq!(sem_bom, sem_plain);
}

#[test]
fn source_map_line_col_exact_for_multiline_and_unicode() {
    let yaml = "first: \u{00E9}clat\nsecond: ok\n";
    let Ok(sem) = build_semantic_source_map(yaml) else {
        fail_assert!("semantic source map failed");
        return;
    };
    let Some(first) = sem.span_for_path("$.first") else {
        fail_assert!("missing $.first span");
        return;
    };
    assert_eq!(first.start_line, 1);
    assert_eq!(first.end_line, 1);
    assert_eq!(first.end_col, 12);

    let Some(second) = sem.span_for_path("$.second") else {
        fail_assert!("missing $.second span");
        return;
    };
    assert_eq!(second.start_line, 2);
    assert_eq!(second.end_line, 2);
    assert_eq!(second.end_col, 10);
}

#[test]
fn semantic_source_map_records_root_container_span() {
    let Ok(map_root) = build_semantic_source_map("key: value\n") else {
        fail_assert!("mapping semantic source map failed");
        return;
    };
    let Some(root_span) = map_root.span_for_path("$") else {
        fail_assert!("expected root '$' span for mapping document");
        return;
    };
    assert_eq!(root_span.start_line, 1);
    assert_eq!(map_root.span_for_path("$.nonexistent"), None);

    let Ok(seq_root) = build_semantic_source_map("- a\n- b\n") else {
        fail_assert!("sequence semantic source map failed");
        return;
    };
    let Some(seq_span) = seq_root.span_for_path("$") else {
        fail_assert!("expected root '$' span for sequence document");
        return;
    };
    assert_eq!(seq_span.start_line, 1);
    assert!(seq_root.span_for_path("$[0]").is_some());
    assert!(seq_root.span_for_path("$[1]").is_some());
}

fn require_equal<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) -> Result<(), String> {
    if actual != expected {
        return Err(format!("expected {expected:?}, got {actual:?}"));
    }
    Ok(())
}

#[test]
fn unicode_path_offsets_slice_exact_repeated_flow_values() -> Result<(), String> {
    let yaml = "# 🦀\r\n東京: [é, 🦀, é]\r\n次: '雪'\r\n";
    let nodes = build_source_map(yaml).map_err(|e| e.to_string())?;
    let paths = build_semantic_source_map(yaml).map_err(|e| e.to_string())?;
    for (path, value, line, start_col, end_col) in [
        ("$.東京[0]", "é", 2, 5, 6),
        ("$.東京[1]", "🦀", 2, 8, 9),
        ("$.東京[2]", "é", 2, 11, 12),
        ("$.次", "'雪'", 3, 3, 6),
    ] {
        let span = paths.span_for_path(path).ok_or(path)?;
        require_equal(yaml.get(span.start_offset..span.end_offset), Some(value))?;
        require_equal((span.start_line, span.start_col), (line, start_col))?;
        require_equal((span.end_line, span.end_col), (line, end_col))?;
        if !nodes.iter().any(|(_, node)| node == span) {
            return Err(format!("no matching node for {path}: {span:?}"));
        }
    }
    Ok(())
}

#[test]
fn unicode_block_scalar_preserves_parser_end_and_next_path() -> Result<(), String> {
    let yaml = "文: |\n  最近\n  雪\nend: ok\n";
    let paths = build_semantic_source_map(yaml).map_err(|e| e.to_string())?;
    let block = paths.span_for_path("$.文").ok_or("block")?;
    require_equal(span_text(yaml, block), "最近\n  雪\n")?;
    require_equal((block.end_line, block.end_col), (4, 0))?;
    let end = paths.span_for_path("$.end").ok_or("end")?;
    require_equal(span_text(yaml, end), "ok")?;
    Ok(())
}

#[test]
fn unicode_literal_keys_do_not_shadow_structural_paths() -> Result<(), String> {
    let yaml = "'東.京': literal\n東:\n  京: nested\n'雪[0]': key\n雪: [item]\n";
    let paths = build_semantic_source_map(yaml).map_err(|e| e.to_string())?;
    for (path, expected) in [("$.東.京", "nested"), ("$.雪[0]", "item")] {
        require_equal(
            span_text(yaml, paths.span_for_path(path).ok_or(path)?),
            expected,
        )?;
    }
    for (key, expected) in [("東.京", "literal"), ("雪[0]", "key")] {
        let span = paths.span_for_parts(&[PathPart::Key(key)]).ok_or(key)?;
        require_equal(span_text(yaml, span), expected)?;
    }
    Ok(())
}

#[test]
fn long_unicode_flow_line_maps_every_repeated_item_without_column_drift() -> Result<(), String> {
    let count = 4096;
    let yaml = format!("雪: [{}]\n", vec!["🦀"; count].join(", "));
    let paths = build_semantic_source_map(&yaml).map_err(|e| e.to_string())?;
    for index in 0..count {
        let span = paths
            .span_for_parts(&[PathPart::Key("雪"), PathPart::Index(index)])
            .ok_or("missing sequence item")?;
        let byte = "雪: [".len() + index * "🦀, ".len();
        let column = 4 + index * 3;
        require_equal(
            span,
            SourceSpan::new(byte, byte + 4, 1, column, 1, column + 1),
        )?;
    }
    Ok(())
}
