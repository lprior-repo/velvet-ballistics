#![forbid(unsafe_code)]

use super::{
    lookup, optional_scalar_text, reject_unknown_fields, require_scalar_in, require_scalar_text_in,
    require_str_in, require_u16,
};
use crate::yaml_ast::types::{ErrorHandlerAst, RetryPolicy, StepAst, StepPrimitive};
use crate::yaml_error::{YamlError, YamlResult};

pub(super) fn parse_retry(node: &saphyr::Yaml<'_>) -> YamlResult<Option<RetryPolicy>> {
    if lookup(node, "retry").is_some() {
        return Err(YamlError::UnknownField {
            field: "retry".into(),
        });
    }
    let Some(sub) = lookup(node, "try_again") else {
        return Ok(None);
    };
    reject_unknown_fields(sub, &["max_attempts", "delay"])?;
    let max_attempts = require_u16(sub, "max_attempts")?;
    let delay = optional_scalar_text(sub, "delay", "try_again.delay")?;
    Ok(Some(RetryPolicy {
        max_attempts,
        delay,
    }))
}

pub(super) fn parse_error_handler(node: &saphyr::Yaml<'_>) -> YamlResult<Option<ErrorHandlerAst>> {
    let Some(sub) = lookup(node, "on_error") else {
        return Ok(None);
    };
    reject_unknown_fields(sub, &["handler"])?;
    let handler = require_str_in(sub, "handler", "on_error.handler")?;
    Ok(Some(ErrorHandlerAst { handler }))
}

pub(super) fn parse_wait(sub: &saphyr::Yaml<'_>) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(sub, &["event", "timeout"])?;
    if lookup(sub, "event").and_then(|value| value.as_str()) == Some("") {
        return Err(YamlError::FieldShape {
            field: "wait.event",
            expected: "non-empty string",
        });
    }
    let event = optional_scalar_text(sub, "event", "wait.event")?;
    let timeout = optional_scalar_text(sub, "timeout", "wait.timeout")?;
    Ok(StepPrimitive::Wait { event, timeout })
}

pub(super) fn parse_ask(sub: &saphyr::Yaml<'_>) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(sub, &["prompt", "timeout"])?;
    let prompt = require_scalar_text_in(sub, "prompt", "ask.prompt")?;
    let timeout = optional_scalar_text(sub, "timeout", "ask.timeout")?;
    Ok(StepPrimitive::Ask { prompt, timeout })
}

pub(super) fn parse_finish(sub: &saphyr::Yaml<'_>) -> YamlResult<StepPrimitive> {
    reject_unknown_fields(sub, &["result"])?;
    let result = require_scalar_in(sub, "result", "finish.result")?;
    Ok(StepPrimitive::Finish { result })
}

pub(super) fn parse_body_steps(node: &saphyr::Yaml<'_>, depth: u16) -> YamlResult<Vec<StepAst>> {
    let Some(seq) = super::lookup(node, "steps") else {
        return Ok(Vec::new());
    };
    let items = super::sequence(seq, "steps")?;
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let next_depth = depth.checked_add(1).ok_or(YamlError::NestingTooDeep {
        depth,
        max: super::MAX_AST_DEPTH,
    })?;
    let mut steps = Vec::with_capacity(items.len());
    for item in items {
        steps.push(super::parse_step_depth(item, next_depth)?);
    }
    Ok(steps)
}
