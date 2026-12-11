#![forbid(unsafe_code)]
//! Duplicate key detection for YAML profile.

use std::collections::HashSet;

use crate::yaml_error::{YamlError, YamlResult};
use crate::yaml_events::{ScalarStyle, YamlEvent};

#[derive(Debug, Clone)]
enum Container {
    Mapping(MappingFrame),
    Sequence,
}

#[derive(Debug, Clone)]
struct MappingFrame {
    keys: HashSet<String>,
    expecting_key: bool,
}

/// Reject duplicate keys in a list of key strings.
pub fn reject_duplicate_keys(keys: &[&str]) -> YamlResult<()> {
    let mut seen = HashSet::with_capacity(keys.len());
    for &key in keys {
        if !seen.insert(key) {
            return Err(YamlError::DuplicateKey { key: key.into() });
        }
    }
    Ok(())
}

/// Extract the YAML core schema suffix from a full (`tag:yaml.org,2002:...`)
/// or shorthand (`!!...`) core tag.
fn core_tag_suffix(tag: &str) -> Option<&str> {
    tag.strip_prefix("tag:yaml.org,2002:")
        .or_else(|| tag.strip_prefix("!!"))
}

/// Identity of a mapping key: quoted scalars stay distinct from plain
/// scalars with the same text, plain integers/floats/booleans/nulls normalize
/// to their typed value, and allowed YAML core tags (`!!str`, `!!int`,
/// `!!bool`, `!!null`, `!!float`) normalize to the same canonical identity as
/// their untagged equivalents.
fn key_identity(value: &str, style: ScalarStyle, tag: Option<&str>) -> String {
    if let Some(tag) = tag {
        return match core_tag_suffix(tag) {
            Some("str") => format!("str:{value}"),
            Some("int") => parse_plain_int(value)
                .map_or_else(|| format!("int:{value}"), |int| format!("int:{int}")),
            Some("bool") => parse_plain_bool(value).map_or_else(
                || format!("bool:{value}"),
                |b| if b { "bool:true" } else { "bool:false" }.to_string(),
            ),
            Some("null") => {
                if is_plain_null(value) {
                    "null:".to_string()
                } else {
                    format!("null:{value}")
                }
            }
            Some("float") => {
                parse_yaml_float(value, false).unwrap_or_else(|| format!("float:{value}"))
            }
            _ => format!("tag:{tag}:{value}"),
        };
    }
    if !matches!(style, ScalarStyle::Plain) {
        return format!("str:{value}");
    }
    if let Some(int) = parse_plain_int(value) {
        return format!("int:{int}");
    }
    if let Some(b) = parse_plain_bool(value) {
        return if b { "bool:true" } else { "bool:false" }.to_string();
    }
    if is_plain_null(value) {
        return "null:".to_string();
    }
    if let Some(float_id) = parse_yaml_float(value, true) {
        return float_id;
    }
    format!("str:{value}")
}

fn parse_plain_bool(value: &str) -> Option<bool> {
    match value {
        "true" | "True" | "TRUE" => Some(true),
        "false" | "False" | "FALSE" => Some(false),
        _ => None,
    }
}

fn is_plain_null(value: &str) -> bool {
    matches!(value, "~" | "null" | "Null" | "NULL" | "")
}

fn parse_yaml_float(value: &str, require_float_syntax: bool) -> Option<String> {
    match value {
        ".nan" | ".NaN" | ".NAN" => return Some("float:nan".to_string()),
        ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" => {
            return Some(format!("float:{:016x}", f64::INFINITY.to_bits()));
        }
        "-.inf" | "-.Inf" | "-.INF" => {
            return Some(format!("float:{:016x}", f64::NEG_INFINITY.to_bits()));
        }
        _ => {}
    }
    if !is_valid_yaml_decimal_float(value, require_float_syntax) {
        return None;
    }
    let parsed: f64 = value.parse().ok()?;
    let canonical = if parsed.to_bits() == (-0.0_f64).to_bits() {
        0.0_f64
    } else {
        parsed
    };
    Some(format!("float:{:016x}", canonical.to_bits()))
}

fn is_valid_yaml_decimal_float(value: &str, require_float_syntax: bool) -> bool {
    let body = value
        .strip_prefix('+')
        .or_else(|| value.strip_prefix('-'))
        .unwrap_or(value);
    if body.is_empty() {
        return false;
    }
    let (mantissa, has_exp) = match body.split_once(['e', 'E']) {
        Some((m, exp)) => {
            let exp_digits = exp
                .strip_prefix('+')
                .or_else(|| exp.strip_prefix('-'))
                .unwrap_or(exp);
            if exp_digits.is_empty() || !exp_digits.bytes().all(|b| b.is_ascii_digit()) {
                return false;
            }
            (m, true)
        }
        None => (body, false),
    };
    let (has_dot, valid_mantissa) = match mantissa.split_once('.') {
        Some((int_part, frac_part)) => {
            let has_digit = !int_part.is_empty() || !frac_part.is_empty();
            let all_digits = int_part.bytes().all(|b| b.is_ascii_digit())
                && frac_part.bytes().all(|b| b.is_ascii_digit());
            (true, has_digit && all_digits)
        }
        None => (
            false,
            !mantissa.is_empty() && mantissa.bytes().all(|b| b.is_ascii_digit()),
        ),
    };
    if !valid_mantissa {
        return false;
    }
    !require_float_syntax || has_dot || has_exp
}

fn parse_plain_int(value: &str) -> Option<i64> {
    // Manual checked parse: no Result is discarded and no lossy conversion
    // hides an overflow (out-of-range keys simply keep string identity).
    // Negative values accumulate downward so i64::MIN (-9223372036854775808)
    // parses without overflowing i64::MAX.
    let (negative, digits, radix) = if let Some(hex) = value.strip_prefix("0x") {
        (false, hex, 16_u32)
    } else if let Some(oct) = value.strip_prefix("0o") {
        (false, oct, 8_u32)
    } else if let Some(neg) = value.strip_prefix('-') {
        (true, neg, 10_u32)
    } else if let Some(pos) = value.strip_prefix('+') {
        (false, pos, 10_u32)
    } else {
        (false, value, 10_u32)
    };
    if digits.is_empty() {
        return None;
    }
    if negative {
        digits.chars().try_fold(0_i64, |acc, c| {
            let digit = i64::from(c.to_digit(radix)?);
            acc.checked_mul(i64::from(radix))?.checked_sub(digit)
        })
    } else {
        digits.chars().try_fold(0_i64, |acc, c| {
            let digit = i64::from(c.to_digit(radix)?);
            acc.checked_mul(i64::from(radix))?.checked_add(digit)
        })
    }
}

/// Reject duplicate mapping keys by tracking state through the event stream.
pub fn reject_duplicate_mapping_keys(events: &[YamlEvent]) -> YamlResult<()> {
    let mut stack: Vec<Container> = Vec::new();
    for event in events {
        match event {
            YamlEvent::MappingStart { span, .. } => {
                reject_container_key(&mut stack, *span)?;
                stack.push(Container::Mapping(MappingFrame {
                    keys: HashSet::new(),
                    expecting_key: true,
                }));
            }
            YamlEvent::MappingEnd { .. } => {
                pop_container(&mut stack, "mapping end without matching start")?;
            }
            YamlEvent::SequenceStart { span, .. } => {
                reject_container_key(&mut stack, *span)?;
                stack.push(Container::Sequence);
            }
            YamlEvent::SequenceEnd { .. } => {
                pop_container(&mut stack, "sequence end without matching start")?;
            }
            YamlEvent::Scalar {
                value,
                style,
                tag,
                span,
                ..
            } => {
                handle_scalar_key(value, *style, tag.as_deref(), *span, &mut stack)?;
            }
            YamlEvent::Alias { .. } => {
                if let Some(Container::Mapping(frame)) = stack.last_mut() {
                    frame.expecting_key = !frame.expecting_key;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn reject_container_key(
    stack: &mut [Container],
    _span: crate::yaml_events::EventSpan,
) -> YamlResult<()> {
    if let Some(Container::Mapping(frame)) = stack.last_mut() {
        if frame.expecting_key {
            return Err(YamlError::FieldShape {
                field: "mapping key",
                expected: "string",
            });
        }
        // Container in value position completes the pending pair.
        frame.expecting_key = true;
    }
    Ok(())
}

fn pop_container(stack: &mut Vec<Container>, reason: &'static str) -> YamlResult<()> {
    match stack.pop() {
        Some(_) => Ok(()),
        None => Err(YamlError::ParseError {
            line: 0,
            reason: reason.into(),
        }),
    }
}

fn handle_scalar_key(
    value: &str,
    style: ScalarStyle,
    tag: Option<&str>,
    span: crate::yaml_events::EventSpan,
    stack: &mut [Container],
) -> YamlResult<()> {
    let Some(container) = stack.last_mut() else {
        return Ok(());
    };
    match container {
        Container::Mapping(frame) if frame.expecting_key => {
            if value == "<<" && tag.is_none_or(|t| t == "tag:yaml.org,2002:merge" || t == "!!merge")
            {
                return Err(YamlError::MergeKeyForbidden {
                    line: span.line,
                    column: span.column,
                });
            }
            let identity = key_identity(value, style, tag);
            if !frame.keys.insert(identity) {
                return Err(YamlError::DuplicateKeyAt {
                    key: value.into(),
                    line: span.line,
                    column: span.column,
                });
            }
            frame.expecting_key = false;
        }
        Container::Mapping(frame) => {
            frame.expecting_key = true;
        }
        Container::Sequence => {}
    }
    Ok(())
}
