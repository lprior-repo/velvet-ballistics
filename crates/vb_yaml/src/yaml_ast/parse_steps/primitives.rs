#![forbid(unsafe_code)]

use super::super::types::*;
use super::tail::parse_body_steps;
use super::{
    lookup, opt_control_str, opt_u32, reject_unknown_fields, require_scalar_text_in,
    require_str_in, require_u16, sequence,
};
use crate::yaml_error::{YamlError, YamlResult};

pub(super) fn parse_set(
    sub: &saphyr::Yaml<'_>,
    primitive: &'static str,
) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(sub, &["output", "value"])?;
    let output = require_str_in(sub, "output", "set.output")?;
    let value = require_scalar_text_in(sub, "value", "set.value")?;
    if primitive == "save" && output.is_empty() {
        return Err(YamlError::FieldShape {
            field: "save.output",
            expected: "non-empty string",
        });
    }
    Ok(StepPrimitive::Set { output, value })
}

pub(super) fn parse_do(sub: &saphyr::Yaml<'_>, primitive: &str) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(sub, &["action", "input", "with"])?;
    let action = require_str_in(sub, "action", "do.action")?;
    let input = match lookup(sub, "input") {
        Some(_) => require_scalar_text_in(sub, "input", "do.input")?,
        None => String::new(),
    };
    if primitive == "run" && action.is_empty() {
        return Err(YamlError::FieldShape {
            field: "run.action",
            expected: "non-empty string",
        });
    }
    Ok(StepPrimitive::Do { action, input })
}

pub(super) fn parse_choose(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(node, &["branches", "otherwise"])?;
    let mut branches = Vec::new();
    if let Some(seq) = lookup(node, "branches") {
        for item in sequence(seq, "choose.branches")? {
            reject_unknown_fields(item, &["when", "steps"])?;
            let when = require_scalar_text_in(item, "when", "choose.branches[].when")?;
            let steps = parse_body_steps(item, depth)?;
            branches.push(ChooseBranch { when, steps });
        }
    }
    let otherwise = opt_control_str(node, "otherwise")?;
    Ok(StepPrimitive::Choose {
        branches,
        otherwise,
    })
}

pub(super) fn parse_foreach(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(node, &["variable", "input", "at_once", "steps"])?;
    let variable = require_str_in(node, "variable", "foreach.variable")?;
    let input = require_scalar_text_in(node, "input", "foreach.input")?;
    let at_once = opt_u32(node, "at_once")?;
    let body = parse_body_steps(node, depth)?;
    Ok(StepPrimitive::ForEach {
        variable,
        input,
        at_once,
        body,
    })
}

pub(super) fn parse_together(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(node, &["branches"])?;
    let mut branches = Vec::new();
    if let Some(seq) = lookup(node, "branches") {
        for item in sequence(seq, "together.branches")? {
            reject_unknown_fields(item, &["label", "steps"])?;
            let label = require_str_in(item, "label", "together.branches[].label")?;
            let steps = parse_body_steps(item, depth)?;
            branches.push(TogetherBranch { label, steps });
        }
    }
    Ok(StepPrimitive::Together { branches })
}

pub(super) fn parse_collect(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(node, &["variable", "source", "pages", "items", "steps"])?;
    let variable = require_str_in(node, "variable", "collect.variable")?;
    let source = require_scalar_text_in(node, "source", "collect.source")?;
    let pages = opt_u32(node, "pages")?;
    let items = opt_u32(node, "items")?;
    let body = parse_body_steps(node, depth)?;
    Ok(StepPrimitive::Collect {
        variable,
        source,
        pages,
        items,
        body,
    })
}

pub(super) fn parse_reduce(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(node, &["variable", "input", "each", "initial", "steps"])?;
    let variable = require_str_in(node, "variable", "reduce.variable")?;
    let input = require_scalar_text_in(node, "input", "reduce.input")?;
    let each = match lookup(node, "each") {
        Some(_) => Some(require_str_in(node, "each", "reduce.each")?),
        None => None,
    };
    let initial = require_scalar_text_in(node, "initial", "reduce.initial")?;
    let body = parse_body_steps(node, depth)?;
    Ok(StepPrimitive::Aggregate {
        variable,
        input,
        each,
        initial,
        body,
    })
}

pub(super) fn parse_repeat(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(node, &["max_attempts", "steps"])?;
    let max_attempts = require_u16(node, "max_attempts")?;
    let body = parse_body_steps(node, depth)?;
    Ok(StepPrimitive::Repeat { max_attempts, body })
}
