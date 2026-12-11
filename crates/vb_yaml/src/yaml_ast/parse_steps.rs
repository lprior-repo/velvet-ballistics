#![forbid(unsafe_code)]
//! Step parsing logic.

use super::parse::{
    MAX_AST_DEPTH, lookup, mapping, opt_control_str, opt_str, opt_u32, reject_unknown_fields,
    require_scalar_in, require_str_in, require_u16, sequence,
};
use super::types::*;
use crate::yaml_error::{YamlError, YamlResult};

mod primitives;
mod tail;
use primitives::{
    parse_choose, parse_collect, parse_do, parse_foreach, parse_reduce, parse_repeat, parse_set,
    parse_together,
};
use tail::{parse_ask, parse_error_handler, parse_finish, parse_retry, parse_wait};

pub(super) fn parse_steps(node: &saphyr::Yaml<'_>) -> YamlResult<Vec<StepAst>> {
    let Some(node) = lookup(node, "steps") else {
        return Err(YamlError::MissingField { field: "steps" });
    };
    let mut steps = Vec::new();
    for item in sequence(node, "steps")? {
        steps.push(parse_step_depth(item, 1)?);
    }
    Ok(steps)
}

fn parse_step_depth(yaml: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepAst> {
    if depth > MAX_AST_DEPTH {
        return Err(YamlError::NestingTooDeep {
            depth,
            max: MAX_AST_DEPTH,
        });
    }
    reject_unknown_step_fields(yaml)?;
    let id = require_str_in(yaml, "id", "step.id")?;
    let name = opt_str(yaml, "name")?;
    let condition = opt_str(yaml, "if")?;
    let primitive = parse_step_primitive(yaml, depth)?;
    let outer = lookup(yaml, "with");
    let inner = lookup(yaml, "do")
        .or_else(|| lookup(yaml, "run"))
        .and_then(|action| lookup(action, "with"));
    if outer.is_some() && inner.is_some() {
        return Err(YamlError::FieldShape {
            field: "with",
            expected: "one action input binding",
        });
    }
    let with = outer
        .or(inner)
        .map(|val| super::parse_fields::parse_author_value_depth(val, depth))
        .transpose()?;
    if with.is_some() && !matches!(primitive, StepPrimitive::Do { .. }) {
        return Err(YamlError::FieldShape {
            field: "with",
            expected: "an action step",
        });
    }
    if let StepPrimitive::Do { input, .. } = &primitive
        && (with.is_some() == !input.is_empty())
    {
        return Err(YamlError::FieldShape {
            field: "do.input",
            expected: "exactly one of input or with",
        });
    }
    let retry = parse_retry(yaml)?;
    let on_error = parse_error_handler(yaml)?;
    let then = opt_control_str(yaml, "then")?;
    Ok(StepAst {
        id,
        name,
        condition,
        primitive,
        with,
        retry,
        on_error,
        then,
    })
}

fn parse_step_primitive(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepPrimitive> {
    let mut selected: Option<(&str, &saphyr::Yaml<'_>)> = None;
    for (key, value) in mapping(node, "step")? {
        let Some(key) = key.as_str() else {
            return Err(YamlError::FieldShape {
                field: "step key",
                expected: "string",
            });
        };
        // Intercept legacy names BEFORE is_primitive() gate to emit correct error
        if key == "parallel" {
            return Err(YamlError::LegacyPrimitive {
                primitive: "parallel",
                canonical: "together",
            });
        }
        if key == "aggregate" {
            return Err(YamlError::LegacyPrimitive {
                primitive: "aggregate",
                canonical: "reduce",
            });
        }
        if key == "foreach" {
            return Err(YamlError::LegacyPrimitive {
                primitive: "foreach",
                canonical: "for_each",
            });
        }
        if is_primitive(key) {
            if selected.is_some() {
                return Err(YamlError::FieldShape {
                    field: "step",
                    expected: "exactly one primitive",
                });
            }
            selected = Some((key, value));
        }
    }
    let Some((kind, sub)) = selected else {
        return Err(YamlError::MissingField {
            field: "step primitive",
        });
    };
    match kind {
        "set" => parse_set(sub, "set"),
        "save" => parse_set(sub, "save"),
        "do" | "run" => parse_do(sub, kind),
        "choose" => parse_choose(sub, depth),
        "for_each" => parse_foreach(sub, depth),
        "together" => parse_together(sub, depth),
        "collect" => parse_collect(sub, depth),
        "reduce" => parse_reduce(sub, depth),
        "repeat" => parse_repeat(sub, depth),
        "wait" => parse_wait(sub),
        "ask" => parse_ask(sub),
        "finish" => parse_finish(sub),
        _ => Err(YamlError::UnknownField { field: kind.into() }),
    }
}

fn is_primitive(field: &str) -> bool {
    matches!(
        field,
        "set"
            | "save"
            | "do"
            | "run"
            | "choose"
            | "for_each"
            | "together"
            | "collect"
            | "reduce"
            | "repeat"
            | "wait"
            | "ask"
            | "finish"
    )
}

fn reject_unknown_step_fields(node: &saphyr::Yaml<'_>) -> YamlResult<()> {
    reject_unknown_fields(
        node,
        &[
            "id",
            "name",
            "if",
            "set",
            "save",
            "do",
            "run",
            "choose",
            "foreach",
            "for_each",
            "together",
            "collect",
            "reduce",
            "repeat",
            "wait",
            "ask",
            "finish",
            "parallel",
            "aggregate",
            "with",
            "try_again",
            "on_error",
            "then",
        ],
    )
}
