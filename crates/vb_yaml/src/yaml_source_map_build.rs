#![forbid(unsafe_code)]

use super::source_map_types::{PathPart, SemanticSourceMap, SourceMap, SourceSpan};
use crate::yaml_error::YamlResult;
use crate::yaml_events::{EventSpan, YamlEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingKey {
    value: Box<str>,
    span: SourceSpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PathContext {
    Mapping {
        path: usize,
        pending_key: Option<PendingKey>,
    },
    Sequence {
        path: usize,
        next_index: usize,
    },
}

pub fn build_source_map(text: &str) -> YamlResult<SourceMap> {
    crate::yaml_profile::validate_yaml_profile(text)?;
    let text = crate::yaml_profile::strip_bom(text);
    let events = crate::yaml_events::collect_events(text)?;
    Ok(source_map_from_events(text, &events))
}

fn source_map_from_events(text: &str, events: &[YamlEvent]) -> SourceMap {
    let offsets = ByteOffsets::new(text);
    let mut spans = Vec::new();

    for event in events {
        let span = offsets.span(event.span());
        match event {
            YamlEvent::MappingStart { .. }
            | YamlEvent::SequenceStart { .. }
            | YamlEvent::Scalar { .. } => {
                spans.push(span);
            }
            _ => {}
        }
    }

    SourceMap { spans }
}

// Saphyr indexes Unicode scalar values. Build the byte translation once,
// independent of event order (container marks can precede earlier marks).
struct ByteOffsets {
    starts: Vec<usize>,
    len: usize,
}

impl ByteOffsets {
    fn new(text: &str) -> Self {
        let starts = if text.is_ascii() {
            Vec::new()
        } else {
            text.char_indices().map(|(byte, _)| byte).collect()
        };
        Self {
            starts,
            len: text.len(),
        }
    }

    fn byte(&self, index: usize) -> usize {
        if self.starts.is_empty() {
            index.min(self.len)
        } else {
            self.starts.get(index).copied().unwrap_or(self.len)
        }
    }

    fn span(&self, span: EventSpan) -> SourceSpan {
        SourceSpan::new(
            self.byte(span.start),
            self.byte(span.end),
            span.line,
            span.column,
            span.end_line,
            span.end_column,
        )
    }
}

pub fn build_semantic_source_map(text: &str) -> YamlResult<SemanticSourceMap> {
    crate::yaml_profile::validate_yaml_profile(text)?;
    let text = crate::yaml_profile::strip_bom(text);
    let events = crate::yaml_events::collect_events(text)?;
    Ok(semantic_source_map_from_events(text, &events))
}

fn semantic_source_map_from_events(text: &str, events: &[YamlEvent]) -> SemanticSourceMap {
    let offsets = ByteOffsets::new(text);
    let mut map = SemanticSourceMap::default();
    let mut stack = Vec::<PathContext>::new();

    for event in events {
        match event {
            YamlEvent::MappingStart { span, .. } => {
                let path = begin_container_path(&mut stack, offsets.span(*span), &mut map);
                stack.push(PathContext::Mapping {
                    path,
                    pending_key: None,
                });
            }
            YamlEvent::SequenceStart { span, .. } => {
                let path = begin_container_path(&mut stack, offsets.span(*span), &mut map);
                stack.push(PathContext::Sequence {
                    path,
                    next_index: 0,
                });
            }
            YamlEvent::MappingEnd { .. } | YamlEvent::SequenceEnd { .. } => {
                let _popped = stack.pop();
            }
            YamlEvent::Scalar { value, span, .. } => {
                visit_scalar(&mut stack, value.as_ref(), offsets.span(*span), &mut map);
            }
            YamlEvent::StreamStart { .. }
            | YamlEvent::StreamEnd { .. }
            | YamlEvent::DocumentStart { .. }
            | YamlEvent::DocumentEnd { .. }
            | YamlEvent::Alias { .. } => {}
        }
    }

    map
}

fn begin_container_path(
    stack: &mut [PathContext],
    span: SourceSpan,
    map: &mut SemanticSourceMap,
) -> usize {
    let Some(parent) = stack.last_mut() else {
        return map.push(span);
    };
    match parent {
        PathContext::Mapping { path, pending_key } => {
            let Some(key) = pending_key.take() else {
                return *path;
            };
            let trigger = matches!(
                key.value.as_ref(),
                "manual" | "schedule" | "event" | "webhook"
            ) && map.child(0, PathPart::Key("when")) == Some(*path);
            map.push_key(*path, key.value, if trigger { key.span } else { span })
        }
        PathContext::Sequence { path, next_index } => {
            let child = map.push_index(*path, *next_index, span);
            *next_index = next_index.saturating_add(1);
            child
        }
    }
}

fn visit_scalar(
    stack: &mut [PathContext],
    value: &str,
    span: SourceSpan,
    map: &mut SemanticSourceMap,
) {
    let Some(parent) = stack.last_mut() else {
        map.push(span);
        return;
    };
    match parent {
        PathContext::Mapping { path, pending_key } => {
            if let Some(key) = pending_key.take() {
                map.push_key(*path, key.value, span);
            } else {
                *pending_key = Some(PendingKey {
                    value: value.into(),
                    span,
                });
            }
        }
        PathContext::Sequence { path, next_index } => {
            map.push_index(*path, *next_index, span);
            *next_index = next_index.saturating_add(1);
        }
    }
}

pub fn span_for_node(map: &SourceMap, node_index: u32) -> Option<SourceSpan> {
    map.span_for_node(node_index)
}
