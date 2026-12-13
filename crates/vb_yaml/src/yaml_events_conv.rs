#![forbid(unsafe_code)]

use super::events_types::{EventSpan, ScalarStyle, YamlEvent};
use crate::yaml_error::{YamlError, YamlResult};

const MAX_COLLECTED_EVENTS: u32 = 400_000;

const MAX_COLLECTED_DEPTH: u16 = 64;

pub fn collect_events(text: &str) -> YamlResult<Vec<YamlEvent>> {
    collect_events_bounded(text, MAX_COLLECTED_EVENTS, MAX_COLLECTED_DEPTH)
}

fn collect_events_bounded(
    text: &str,
    max_events: u32,
    max_depth: u16,
) -> YamlResult<Vec<YamlEvent>> {
    let mut parser = saphyr_parser::Parser::new_from_str(text);
    let mut events = Vec::new();
    let mut event_count: u32 = 0;
    let mut depth: u16 = 0;

    while let Some(result) = parser.next_event() {
        let (event, span) = result.map_err(|e| YamlError::ParseError {
            line: e.marker().line(),
            reason: e.info().into(),
        })?;
        event_count = event_count
            .checked_add(1)
            .ok_or(YamlError::NodeLimitExceeded {
                count: u32::MAX,
                max: max_events,
            })?;
        if event_count > max_events {
            return Err(YamlError::NodeLimitExceeded {
                count: event_count,
                max: max_events,
            });
        }
        match &event {
            saphyr_parser::Event::MappingStart(..) | saphyr_parser::Event::SequenceStart(..) => {
                depth = depth.checked_add(1).ok_or(YamlError::NestingTooDeep {
                    depth,
                    max: max_depth,
                })?;
                if depth > max_depth {
                    return Err(YamlError::NestingTooDeep {
                        depth,
                        max: max_depth,
                    });
                }
            }
            saphyr_parser::Event::MappingEnd | saphyr_parser::Event::SequenceEnd => {
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        events.push(convert_event(event, span));
    }

    Ok(events)
}

pub fn convert_event(event: saphyr_parser::Event<'_>, span: saphyr_parser::Span) -> YamlEvent {
    let span = EventSpan::from_parser_span(span);
    match event {
        saphyr_parser::Event::StreamStart => YamlEvent::StreamStart { span },
        saphyr_parser::Event::StreamEnd | saphyr_parser::Event::Nothing => {
            YamlEvent::StreamEnd { span }
        }
        saphyr_parser::Event::DocumentStart(explicit) => {
            YamlEvent::DocumentStart { explicit, span }
        }
        saphyr_parser::Event::DocumentEnd => YamlEvent::DocumentEnd { span },
        saphyr_parser::Event::Alias(anchor_id) => YamlEvent::Alias { anchor_id, span },
        saphyr_parser::Event::Scalar(value, style, anchor_id, tag) => YamlEvent::Scalar {
            value: value.into(),
            style: ScalarStyle::from_parser(style),
            anchor_id,
            tag: tag.map(|t| format_tag(&t)),
            span,
        },
        saphyr_parser::Event::SequenceStart(anchor_id, tag) => YamlEvent::SequenceStart {
            anchor_id,
            tag: tag.map(|t| format_tag(&t)),
            span,
        },
        saphyr_parser::Event::SequenceEnd => YamlEvent::SequenceEnd { span },
        saphyr_parser::Event::MappingStart(anchor_id, tag) => YamlEvent::MappingStart {
            anchor_id,
            tag: tag.map(|t| format_tag(&t)),
            span,
        },
        saphyr_parser::Event::MappingEnd => YamlEvent::MappingEnd { span },
    }
}

fn format_tag(tag: &saphyr_parser::Tag) -> Box<str> {
    format!("{}{}", tag.handle, tag.suffix).into_boxed_str()
}
