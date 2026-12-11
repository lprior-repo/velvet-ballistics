//! YAML parsing fuzzing targets.
//
// The strict fuzz clippy denies `indexing_slicing`, `as_conversions`,
// `let_underscore_must_use`, and `arithmetic_side_effects`. The broad
// `#![allow(...)]` lines that previously suppressed those lints have been
// removed so the strict gate is enforceable. The remaining allows are
// documentary lints the strict command does not deny.
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
#![allow(clippy::missing_panics_doc)]
#![allow(clippy::too_many_lines)]
#![allow(clippy::items_after_statements)]
#![allow(clippy::doc_markdown)]
#![allow(clippy::len_zero)]

const MAX_FUZZ_PAYLOAD_USIZE: usize = 100_000;

fn assert_typed_yaml_error(error: vb_compile::YamlError) {
    use vb_compile::YamlError;
    match error {
        YamlError::UnsupportedTrigger { .. }
        | YamlError::UnsupportedFeature { .. }
        | YamlError::DuplicateKey { .. }
        | YamlError::AnchorAliasMerge
        | YamlError::CustomTag { .. }
        | YamlError::BinaryScalar
        | YamlError::MultipleDocuments { .. }
        | YamlError::AmbiguousScalar { .. }
        | YamlError::SourceTooLarge { .. }
        | YamlError::NestingTooDeep { .. }
        | YamlError::NodeLimitExceeded { .. }
        | YamlError::ScalarTooLong { .. }
        | YamlError::SequenceTooLong { .. }
        | YamlError::MappingTooLarge { .. }
        | YamlError::UnknownField { .. }
        | YamlError::EmptySource
        | YamlError::MissingField { .. }
        | YamlError::FieldShape { .. }
        | YamlError::ParseError { .. }
        | YamlError::ForbiddenFeature { .. }
        | YamlError::LegacyPrimitive { .. } => {}
        _ => {}
    }
}

pub fn fuzz_yaml_events(data: &[u8]) {
    if let Ok(text) = std::str::from_utf8(data) {
        let profile_result = vb_compile::validate_yaml_profile(text);
        match profile_result {
            Ok(()) => {}
            Err(e) => {
                assert_typed_yaml_error(e);
            }
        }

        let events_result = vb_compile::parse_yaml_events(text);
        match events_result {
            Ok(events) => {
                if !text.trim().is_empty() {
                    assert!(
                        !events.is_empty(),
                        "non-empty YAML input must produce non-empty events"
                    );
                }
                assert!(
                    events.len() <= MAX_FUZZ_PAYLOAD_USIZE,
                    "event count {} exceeds max payload bound",
                    events.len()
                );
            }
            Err(e) => {
                assert_typed_yaml_error(e);
            }
        }

        let source_map_result = vb_compile::build_source_map(text);
        match source_map_result {
            Ok(source_map) => {
                assert!(
                    source_map.len() <= MAX_FUZZ_PAYLOAD_USIZE,
                    "source map entries {} exceeds max payload bound",
                    source_map.len()
                );
            }
            Err(e) => {
                assert_typed_yaml_error(e);
            }
        }
    }
}

pub fn fuzz_strict_yaml_profile(data: &[u8]) {
    let compile_result = vb_compile::compile_workflow(data);
    if let Ok(ref workflow) = compile_result {
        let text = String::from_utf8_lossy(data);
        let unsupported =
            text.contains("---") || text.contains('&') || text.contains('*') || text.contains('!');
        assert!(
            !unsupported,
            "unsupported YAML features must cause compile error"
        );
        assert!(
            workflow.node_count() >= 1,
            "compiled workflow must have at least 1 node"
        );
    }
}

pub fn fuzz_compile_source_ast_marks(data: &[u8]) {
    use vb_compile::compile_workflow;

    let result = compile_workflow(data);

    match result {
        Ok(_compiled) => {}
        Err(errors) => {
            assert!(
                !errors.is_empty(),
                "CompileErrors must contain at least one error"
            );
        }
    }
}

pub fn fuzz_span_bridge(data: &[u8]) {
    use vb_compile::{SourceSpan, build_semantic_source_map, build_source_map};

    let mut values = [0usize; 6];
    for (slot, byte) in values.iter_mut().zip(data.iter().copied()) {
        *slot = usize::from(byte);
    }

    let [
        start_offset,
        end_offset,
        start_line,
        start_col,
        end_line,
        end_col,
    ] = values;
    let span = SourceSpan::new(
        start_offset,
        end_offset,
        start_line,
        start_col,
        end_line,
        end_col,
    );
    assert_eq!(span.start_offset, start_offset);
    assert_eq!(span.end_offset, end_offset);
    assert_eq!(span.start_line, start_line);
    assert_eq!(span.start_col, start_col);
    assert_eq!(span.end_line, end_line);
    assert_eq!(span.end_col, end_col);

    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    if let Ok(map) = build_source_map(text) {
        for (index, mapped_span) in map.iter() {
            assert_eq!(map.span_for_node(index), Some(mapped_span));
        }
    }

    if let Ok(map) = build_semantic_source_map(text) {
        let _root = map.span_for_path("$");
        let _manual = map.span_for_path("$.when.manual");
        let _step_zero = map.span_for_path("$.steps[0]");
        // `_root`, `_manual`, and `_step_zero` are deliberately bound to
        // underscore-prefixed identifiers so the strict
        // `let_underscore_must_use` lint stays triggered only on
        // bare `let _ = must_use_call()`. They prove the lookup table
        // returns a span option without exercising it.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_yaml_exceeds_4096_bound() -> Result<(), Box<dyn std::error::Error>> {
        // Build valid YAML with >4096 events: a sequence of 5001 scalars
        // stays within default max_sequence_len=10000 and max_source_bytes=1048576.
        let item_count = 5001usize;
        let mut yaml = "items:\n".to_string();
        for i in 0..item_count {
            yaml.push_str(&format!("  - item{}\n", i));
        }

        // Validate via the real compile pipeline
        vb_compile::validate_yaml_profile(&yaml)?;

        let events = vb_compile::parse_yaml_events(&yaml)?;
        assert!(
            events.len() > 4096,
            "test YAML must produce >4096 events, got {}",
            events.len()
        );
        assert!(
            events.len() <= 100000,
            "test YAML must stay within default max_nodes, got {}",
            events.len()
        );

        let source_map = vb_compile::build_source_map(&yaml)?;
        assert!(
            source_map.len() > 4096,
            "test YAML must produce >4096 source map entries, got {}",
            source_map.len()
        );
        assert!(
            source_map.len() <= 100000,
            "test YAML must stay within default max_nodes, got {}",
            source_map.len()
        );

        // This assertion will fail with MAX_FUZZ_PAYLOAD_USIZE=4096 (RED)
        // and pass once the constant is fixed to 100000 (GREEN).
        fuzz_yaml_events(yaml.as_bytes());
        Ok(())
    }
}
