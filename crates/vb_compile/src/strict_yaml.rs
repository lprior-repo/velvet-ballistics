#![forbid(unsafe_code)]
//! Strict YAML profile event checks for the cold compiler boundary.
//!
//! This module intentionally lives in `vb-compiler`, not in runtime crates.
//! Runtime crates never depend on YAML parser crates.

use crate::{CompileError, SourceMark};
use saphyr_parser::{Event, Parser, Span};

/// Rejects YAML stream/profile features before semantic compilation.
pub fn reject_unsupported_profile_events(text: &str) -> Result<(), CompileError> {
    event_profile(text).and_then(StrictYamlProfile::validate)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StrictYamlProfile {
    document_count: usize,
}

impl StrictYamlProfile {
    fn validate(self) -> Result<(), CompileError> {
        match self.document_count {
            0 => Err(CompileError::EmptySource),
            1 => Ok(()),
            count => Err(CompileError::DocumentCount { count }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Container {
    Mapping { expecting_key: bool },
    Sequence,
}

fn event_profile(text: &str) -> Result<StrictYamlProfile, CompileError> {
    let mut parser = Parser::new_from_str(text);
    let mut stack = Vec::new();
    let mut document_count = 0_usize;
    while let Some((event, mark)) = parser.next_event().transpose()? {
        validate_event(&event, mark)?;
        track_containers(&event, mark, &mut stack)?;
        document_count = count_document(document_count, &event)?;
    }
    Ok(StrictYamlProfile { document_count })
}

fn advance_parent_mapping(stack: &mut [Container]) {
    if let Some(Container::Mapping { expecting_key }) = stack.last_mut() {
        *expecting_key = !*expecting_key;
    }
}

fn track_containers(
    event: &Event<'_>,
    mark: Span,
    stack: &mut Vec<Container>,
) -> Result<(), CompileError> {
    match event {
        Event::MappingStart(_, _) => {
            advance_parent_mapping(stack);
            stack.push(Container::Mapping {
                expecting_key: true,
            });
        }
        Event::SequenceStart(_, _) => {
            advance_parent_mapping(stack);
            stack.push(Container::Sequence);
        }
        Event::MappingEnd | Event::SequenceEnd => {
            stack.pop();
        }
        Event::Scalar(value, _, _, _) => {
            if let Some(Container::Mapping { expecting_key }) = stack.last_mut() {
                if *expecting_key && value.as_ref() == "<<" {
                    return Err(CompileError::MergeKeyForbidden {
                        mark: SourceMark::from_parser_span(mark),
                    });
                }
                *expecting_key = !*expecting_key;
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_event(event: &Event<'_>, mark: Span) -> Result<(), CompileError> {
    match event {
        Event::Alias(_) => Err(CompileError::AliasForbidden {
            mark: SourceMark::from_parser_span(mark),
        }),
        Event::MappingStart(anchor, tag)
        | Event::SequenceStart(anchor, tag)
        | Event::Scalar(_, _, anchor, tag) => {
            reject_anchor(*anchor, mark)?;
            reject_tag(tag.as_deref(), mark)
        }
        _ => Ok(()),
    }
}

fn count_document(count: usize, event: &Event<'_>) -> Result<usize, CompileError> {
    if matches!(event, Event::DocumentStart(_)) {
        count
            .checked_add(1)
            .ok_or(CompileError::DocumentCount { count: usize::MAX })
    } else {
        Ok(count)
    }
}

fn reject_anchor(anchor: usize, mark: Span) -> Result<(), CompileError> {
    if anchor == 0 {
        Ok(())
    } else {
        Err(CompileError::AnchorForbidden {
            mark: SourceMark::from_parser_span(mark),
        })
    }
}

fn reject_tag(tag: Option<&saphyr_parser::Tag>, mark: Span) -> Result<(), CompileError> {
    match tag {
        None => Ok(()),
        Some(tag) if is_merge_tag(tag) => Err(CompileError::MergeKeyForbidden {
            mark: SourceMark::from_parser_span(mark),
        }),
        Some(tag) if is_core_tag(tag) => Ok(()),
        Some(_) => Err(CompileError::TagForbidden {
            mark: SourceMark::from_parser_span(mark),
        }),
    }
}

fn is_merge_tag(tag: &saphyr_parser::Tag) -> bool {
    let core_handle = tag.handle == "tag:yaml.org,2002:" || tag.handle == "!!";
    core_handle && tag.suffix == "merge"
}

/// YAML core-schema tags (`!!str`, `!!int`, ...) are allowed everywhere in
/// the compiler, matching the `vb_yaml` profile.
fn is_core_tag(tag: &saphyr_parser::Tag) -> bool {
    let core_handle = tag.handle == "tag:yaml.org,2002:" || tag.handle == "!!";
    core_handle
        && matches!(
            tag.suffix.as_str(),
            "str" | "int" | "float" | "bool" | "null" | "seq" | "map"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use saphyr_parser::Marker;

    #[test]
    fn classifies_alias_events_as_alias_diagnostics() {
        let mark = Span::empty(Marker::new(4, 1, 5));
        let result = validate_event(&Event::Alias(1), mark);

        assert!(matches!(
            result,
            Err(CompileError::AliasForbidden { mark })
                if mark == SourceMark::from_parser_span(Span::empty(Marker::new(4, 1, 5)))
        ));
    }

    #[test]
    fn classifies_anchored_nodes_as_anchor_diagnostics() {
        let mark = Span::empty(Marker::new(2, 1, 3));
        let result = validate_event(&Event::SequenceStart(7, None), mark);

        assert!(matches!(
            result,
            Err(CompileError::AnchorForbidden { mark })
                if mark == SourceMark::from_parser_span(Span::empty(Marker::new(2, 1, 3)))
        ));
    }

    #[test]
    fn rejects_merge_key_in_mapping() {
        let result = reject_unsupported_profile_events("a: 1\n<<:\n  b: 2\n");

        assert!(matches!(
            result,
            Err(CompileError::MergeKeyForbidden { .. })
        ));
    }

    #[test]
    fn rejects_explicit_merge_tag() {
        let result = reject_unsupported_profile_events("a: !!merge foo\n");

        assert!(matches!(
            result,
            Err(CompileError::MergeKeyForbidden { .. })
        ));
    }

    #[test]
    fn allows_double_lt_as_mapping_value() {
        let result = reject_unsupported_profile_events("op: \"<<\"\n");

        assert!(result.is_ok());
    }
}
