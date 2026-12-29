#![forbid(unsafe_code)]

use super::types::*;
use crate::yaml_error::{YamlError, YamlResult};

pub(super) const MAX_AST_DEPTH: u16 = 64;

pub(super) fn lookup<'a>(node: &'a saphyr::Yaml<'_>, key: &str) -> Option<&'a saphyr::Yaml<'a>> {
    node.as_mapping_get(key)
}

pub(super) fn mapping<'a>(
    node: &'a saphyr::Yaml<'a>,
    field: &'static str,
) -> YamlResult<&'a saphyr::Mapping<'a>> {
    node.as_mapping().ok_or(YamlError::FieldShape {
        field,
        expected: "mapping",
    })
}

pub(super) fn sequence<'a>(
    node: &'a saphyr::Yaml<'a>,
    field: &'static str,
) -> YamlResult<&'a saphyr::Sequence<'a>> {
    node.as_sequence().ok_or(YamlError::FieldShape {
        field,
        expected: "sequence",
    })
}

pub(super) fn reject_unknown_fields(node: &saphyr::Yaml<'_>, allowed: &[&str]) -> YamlResult<()> {
    for (key, _) in mapping(node, "mapping")? {
        let Some(key) = key.as_str() else {
            return Err(YamlError::FieldShape {
                field: "mapping key",
                expected: "string",
            });
        };
        if !allowed.contains(&key) {
            return Err(YamlError::UnknownField { field: key.into() });
        }
    }
    Ok(())
}

pub(super) fn require_str(node: &saphyr::Yaml<'_>, field: &'static str) -> YamlResult<String> {
    match lookup(node, field) {
        None => Err(YamlError::MissingField { field }),
        Some(v) => match v.as_str() {
            Some(s) if !s.is_empty() => Ok(s.to_string()),
            _ => Err(YamlError::FieldShape {
                field,
                expected: "non-empty string",
            }),
        },
    }
}

pub(super) fn require_scalar_text_in(
    node: &saphyr::Yaml<'_>,
    field: &str,
    context: &'static str,
) -> YamlResult<String> {
    match lookup(node, field) {
        None => Err(YamlError::MissingField { field: context }),
        Some(v) => {
            if let Some(s) = v.as_str() {
                if !s.is_empty() {
                    return Ok(s.to_string());
                }
            }
            if let Some(i) = v.as_integer() {
                return Ok(i.to_string());
            }
            Err(YamlError::FieldShape {
                field: context,
                expected: "non-empty string or integer scalar",
            })
        }
    }
}

pub(super) fn require_str_in(
    node: &saphyr::Yaml<'_>,
    field: &str,
    context: &'static str,
) -> YamlResult<String> {
    match lookup(node, field) {
        None => Err(YamlError::MissingField { field: context }),
        Some(v) => match v.as_str() {
            Some(s) if !s.is_empty() => Ok(s.to_string()),
            _ => Err(YamlError::FieldShape {
                field: context,
                expected: "non-empty string",
            }),
        },
    }
}

pub(super) fn require_scalar_in(
    node: &saphyr::Yaml<'_>,
    field: &str,
    context: &'static str,
) -> YamlResult<ScalarValue> {
    match lookup(node, field) {
        None => Err(YamlError::MissingField { field: context }),
        Some(v) => match v.as_str() {
            Some(s) if !s.is_empty() => Ok(ScalarValue::String(s.to_string())),
            _ => match v.as_integer() {
                Some(i) => Ok(ScalarValue::Integer(i)),
                None => Err(YamlError::FieldShape {
                    field: context,
                    expected: "string or integer scalar in i64 range",
                }),
            },
        },
    }
}

pub(super) fn optional_scalar_text(
    node: &saphyr::Yaml<'_>,
    field: &'static str,
    label: &'static str,
) -> YamlResult<Option<String>> {
    match lookup(node, field) {
        Some(value) => {
            if let Some(s) = value.as_str() {
                if !s.is_empty() {
                    return Ok(Some(s.to_string()));
                }
            }
            if let Some(i) = value.as_integer() {
                return Ok(Some(i.to_string()));
            }
            Err(YamlError::FieldShape {
                field: label,
                expected: "string or integer scalar",
            })
        }
        None => Ok(None),
    }
}

pub(super) fn opt_str(node: &saphyr::Yaml<'_>, field: &'static str) -> YamlResult<Option<String>> {
    match lookup(node, field) {
        None => Ok(None),
        Some(v) => match v.as_str() {
            Some(s) => Ok(Some(s.to_string())),
            None => Err(YamlError::FieldShape {
                field,
                expected: "string",
            }),
        },
    }
}

pub(super) fn opt_control_str(
    node: &saphyr::Yaml<'_>,
    field: &'static str,
) -> YamlResult<Option<String>> {
    match lookup(node, field) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .filter(|value| !value.is_empty())
            .map(|value| Some(value.to_owned()))
            .ok_or(YamlError::FieldShape {
                field,
                expected: "a non-empty string",
            }),
    }
}

pub(super) fn opt_u32(node: &saphyr::Yaml<'_>, field: &'static str) -> YamlResult<Option<u32>> {
    match lookup(node, field) {
        None => Ok(None),
        Some(v) => match v.as_integer() {
            Some(i) => match u32::try_from(i) {
                Ok(n) => Ok(Some(n)),
                Err(_) => Err(YamlError::FieldShape {
                    field,
                    expected: "u32 integer in range 0..=4294967295",
                }),
            },
            None => Err(YamlError::FieldShape {
                field,
                expected: "u32 integer",
            }),
        },
    }
}

pub(super) fn require_u16(node: &saphyr::Yaml<'_>, field: &'static str) -> YamlResult<u16> {
    match lookup(node, field) {
        None => Err(YamlError::MissingField { field }),
        Some(v) => {
            v.as_integer()
                .and_then(|i| u16::try_from(i).ok())
                .ok_or(YamlError::FieldShape {
                    field,
                    expected: "u16 integer",
                })
        }
    }
}
