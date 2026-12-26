#![forbid(unsafe_code)]

use crate::yaml_error::{YamlError, YamlResult};
use crate::yaml_events::YamlEvent;
use crate::yaml_limits::YamlLimits;

use super::profile_dupkeys::reject_duplicate_mapping_keys;

mod event_collect;
pub(crate) use event_collect::collect_and_validate_events;

pub fn validate_yaml_profile(text: &str) -> YamlResult<()> {
    let limits = YamlLimits::default();
    validate_yaml_profile_with_limits(text, &limits)
}

pub(crate) fn strip_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub(crate) fn check_encoding(text: &str) -> YamlResult<()> {
    if text.starts_with('\u{fffd}')
        || text.as_bytes().starts_with(b"\xff\xfe")
        || text.as_bytes().starts_with(b"\xfe\xff")
    {
        return Err(YamlError::UnsupportedEncoding);
    }
    if text.contains('\x00') {
        let nul = text.bytes().filter(|b| *b == 0).count();
        if nul.saturating_mul(4) >= text.len() && nul >= 2 {
            return Err(YamlError::UnsupportedEncoding);
        }
    }
    Ok(())
}

pub(crate) fn reject_directives(text: &str) -> YamlResult<()> {
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('%') {
            return Err(YamlError::ForbiddenFeature {
                detail: "yaml_directive",
            });
        }
        break;
    }
    Ok(())
}

pub fn validate_yaml_profile_with_limits(text: &str, limits: &YamlLimits) -> YamlResult<()> {
    check_source_size(text, limits.max_source_bytes)?;
    let text = strip_bom(text);
    check_encoding(text)?;
    reject_directives(text)?;
    check_null_bytes_in_source(text)?;
    let events = collect_and_validate_events(text, limits)?;
    reject_forbidden_features(&events)?;
    reject_multiple_documents(&events)?;
    reject_anchors_aliases_merges(&events)?;
    reject_duplicate_mapping_keys(&events)?;
    check_scalar_ambiguity(&events)?;
    Ok(())
}

pub(crate) fn check_source_size(text: &str, max_bytes: usize) -> YamlResult<()> {
    let size = text.len();
    if size > max_bytes {
        return Err(YamlError::SourceTooLarge {
            size,
            max: max_bytes,
        });
    }
    Ok(())
}

pub(crate) fn check_scalar_length(value: &str, max_bytes: usize) -> YamlResult<()> {
    let len = value.len();
    if len > max_bytes {
        return Err(YamlError::ScalarTooLong {
            len,
            max: max_bytes,
        });
    }
    Ok(())
}

pub(crate) fn check_null_bytes(value: &str) -> YamlResult<()> {
    if value.contains('\x00') {
        return Err(YamlError::ForbiddenFeature {
            detail: "null_byte_in_scalar",
        });
    }
    Ok(())
}

pub(crate) fn check_null_bytes_in_source(text: &str) -> YamlResult<()> {
    if text.contains('\x00') {
        return Err(YamlError::ForbiddenFeature {
            detail: "null_byte_in_source",
        });
    }
    Ok(())
}

pub fn reject_forbidden_features(events: &[YamlEvent]) -> YamlResult<()> {
    for event in events {
        if let Some(tag) = event.tag()
            && !is_allowed_tag(tag)
        {
            return Err(YamlError::CustomTag { tag: tag.into() });
        }
        if let YamlEvent::Scalar { style, value, .. } = event {
            reject_binary_scalar(value, *style);
        }
    }
    Ok(())
}

const ALLOWED_CORE_TAG_SUFFIXES: &[&str] = &["str", "int", "float", "bool", "null", "seq", "map"];

pub(crate) fn is_allowed_tag(tag: &str) -> bool {
    if let Some(suffix) = tag.strip_prefix("tag:yaml.org,2002:") {
        return ALLOWED_CORE_TAG_SUFFIXES.contains(&suffix);
    }
    if let Some(suffix) = tag.strip_prefix("!!") {
        return ALLOWED_CORE_TAG_SUFFIXES.contains(&suffix);
    }
    false
}

pub(crate) fn reject_binary_scalar(_value: &str, _style: crate::yaml_events::ScalarStyle) {}

pub fn reject_anchors_aliases_merges(events: &[YamlEvent]) -> YamlResult<()> {
    for event in events {
        match event {
            YamlEvent::Alias { .. } => {
                return Err(YamlError::AnchorAliasMerge);
            }
            YamlEvent::Scalar { anchor_id, tag, .. }
            | YamlEvent::SequenceStart { anchor_id, tag, .. }
            | YamlEvent::MappingStart { anchor_id, tag, .. } => {
                if *anchor_id != 0 {
                    return Err(YamlError::AnchorAliasMerge);
                }
                if let Some(t) = tag
                    && is_merge_key_tag(t)
                {
                    return Err(YamlError::AnchorAliasMerge);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn is_merge_key_tag(tag: &str) -> bool {
    tag == "tag:yaml.org,2002:merge" || tag == "!!merge"
}

pub fn reject_multiple_documents(events: &[YamlEvent]) -> YamlResult<()> {
    let count = events.iter().filter(|e| e.is_document_start()).count();
    if count > 1 {
        return Err(YamlError::MultipleDocuments { count });
    }
    Ok(())
}

pub fn reject_yaml_1_1_ambiguous_scalars(scalars: &[&str]) -> YamlResult<()> {
    for scalar in scalars {
        if is_yaml_1_1_ambiguous(scalar) {
            return Err(YamlError::AmbiguousScalar {
                scalar: (*scalar).into(),
            });
        }
    }
    Ok(())
}

fn is_yaml_1_1_ambiguous(scalar: &str) -> bool {
    scalar.eq_ignore_ascii_case("yes")
        || scalar.eq_ignore_ascii_case("no")
        || scalar.eq_ignore_ascii_case("on")
        || scalar.eq_ignore_ascii_case("off")
        || scalar.eq_ignore_ascii_case("y")
        || scalar.eq_ignore_ascii_case("n")
}

/// The spelling to write instead of a plain scalar that the parser would read as something other
/// than the text it looks like: a boolean or null in another case, or an integer with leading
/// zeros (which the parser reads in base 10, not as octal). `None` means the spelling is fine.
fn non_canonical_spelling(scalar: &str) -> Option<String> {
    match scalar {
        "True" | "TRUE" => return Some("true".to_owned()),
        "False" | "FALSE" => return Some("false".to_owned()),
        "Null" | "NULL" => return Some("null".to_owned()),
        _ => {}
    }
    let (sign, digits) = match scalar.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", scalar.strip_prefix('+').unwrap_or(scalar)),
    };
    let leading_zero = digits.len() > 1 && digits.starts_with('0');
    if !leading_zero || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let significant = digits.trim_start_matches('0');
    let significant = if significant.is_empty() {
        "0"
    } else {
        significant
    };
    Some(format!("{sign}{significant}"))
}

pub(crate) fn check_scalar_ambiguity(events: &[YamlEvent]) -> YamlResult<()> {
    for event in events {
        if let YamlEvent::Scalar { value, style, .. } = event
            && *style == crate::yaml_events::ScalarStyle::Plain
        {
            if is_yaml_1_1_ambiguous(value) {
                return Err(YamlError::AmbiguousScalar {
                    scalar: value.clone(),
                });
            }
            if let Some(accepted) = non_canonical_spelling(value) {
                return Err(YamlError::NonCanonicalScalar {
                    scalar: value.clone(),
                    accepted: accepted.into_boxed_str(),
                });
            }
        }
    }
    Ok(())
}
