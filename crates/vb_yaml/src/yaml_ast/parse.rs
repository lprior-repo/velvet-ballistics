#![forbid(unsafe_code)]
//! Parsing entry points for the AST.
//!
//! This module provides the high-level parsing functions that convert
//! raw YAML text into typed AST structures.

use saphyr::LoadableYamlNode;

use crate::yaml_error::{YamlError, YamlResult};

use super::parse_fields::{parse_examples, parse_inputs, parse_result, parse_secrets, parse_vars};
use super::parse_steps::parse_steps;
use super::parse_trigger::parse_trigger;
use super::types::*;

pub(super) use super::parse_helpers::{
    MAX_AST_DEPTH, lookup, mapping, opt_control_str, opt_str, opt_u32, reject_unknown_fields,
    require_scalar_in, require_str, require_str_in, require_u16, sequence,
};

// ---------------------------------------------------------------------------
// Parse entry points
// ---------------------------------------------------------------------------

/// Parse YAML text into a [`WorkflowSource`] AST.
///
/// This is a low-level function. Prefer [`crate::parse_workflow_source`] which
/// runs profile validation first.
pub(crate) fn parse_workflow_ast(text: &str) -> YamlResult<WorkflowSource> {
    let docs = saphyr::Yaml::load_from_str(text).map_err(|e| YamlError::ParseError {
        line: e.marker().line(),
        reason: e.info().into(),
    })?;

    if docs.len() > 1 {
        return Err(YamlError::MultipleDocuments { count: docs.len() });
    }

    let root = docs.into_iter().next().ok_or(YamlError::EmptySource)?;
    parse_workflow_from_yaml(&root)
}

/// Parse a single workflow document from a loaded saphyr Yaml node.
fn parse_workflow_from_yaml(root: &saphyr::Yaml<'_>) -> YamlResult<WorkflowSource> {
    if !root.is_mapping() {
        return Err(YamlError::FieldShape {
            field: "workflow",
            expected: "mapping",
        });
    }

    let version = require_str(root, "version")?;
    let name = require_str(root, "name")?;
    reject_unknown_fields(
        root,
        &[
            "version", "name", "when", "inputs", "vars", "secrets", "steps", "result", "examples",
        ],
    )?;
    let trigger = parse_trigger(root)?;
    let inputs = parse_inputs(root)?;
    let vars = parse_vars(root)?;
    let secrets = parse_secrets(root)?;
    let steps = parse_steps(root)?;
    let result = parse_result(root)?;
    let examples = parse_examples(root)?;

    Ok(WorkflowSource::new(WorkflowSourceParts {
        version,
        name,
        trigger,
        inputs,
        vars,
        secrets,
        steps,
        result,
        examples,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_nested_repeat_workflow(depth: usize) -> String {
        let mut out = String::from(
            "version: velvet-ballistics/v1\nname: deep_steps\nwhen:\n  manual: {}\nsteps:\n",
        );
        for level in 0..depth {
            let indent = "  ".repeat(level.saturating_mul(2).saturating_add(1));
            out.push_str(&format!("{indent}- id: s{level}\n"));
            let inner = "  ".repeat(level.saturating_mul(2).saturating_add(2));
            out.push_str(&format!("{inner}repeat:\n"));
            let body = "  ".repeat(level.saturating_mul(2).saturating_add(3));
            out.push_str(&format!("{body}max_attempts: 1\n"));
            if level.saturating_add(1) < depth {
                out.push_str(&format!("{body}steps:\n"));
            } else {
                out.push_str(&format!("{body}steps: []\n"));
            }
        }
        out
    }

    #[test]
    fn parse_workflow_ast_rejects_multiple_documents() {
        let yaml = "---\nversion: velvet-ballistics/v1\nname: a\nwhen:\n  manual: {}\nsteps: []\n---\nversion: velvet-ballistics/v1\nname: b\nwhen:\n  manual: {}\nsteps: []\n";
        assert_eq!(
            parse_workflow_ast(yaml),
            Err(YamlError::MultipleDocuments { count: 2 })
        );
    }

    #[test]
    fn parse_workflow_ast_rejects_deep_author_value_nesting() {
        let depth = usize::from(MAX_AST_DEPTH).saturating_add(1);
        let nested = format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        let yaml = format!(
            "version: velvet-ballistics/v1\nname: deep_val\nwhen:\n  manual: {{}}\nvars:\n  x: {nested}\nsteps: []\n"
        );
        assert_eq!(
            parse_workflow_ast(&yaml),
            Err(YamlError::NestingTooDeep {
                depth: MAX_AST_DEPTH.saturating_add(1),
                max: MAX_AST_DEPTH,
            })
        );
    }

    #[test]
    fn parse_workflow_ast_accepts_author_value_nesting_at_cap() {
        let depth = usize::from(MAX_AST_DEPTH);
        let nested = format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        let yaml = format!(
            "version: velvet-ballistics/v1\nname: cap_val\nwhen:\n  manual: {{}}\nvars:\n  x: {nested}\nsteps: []\n"
        );
        assert!(parse_workflow_ast(&yaml).is_ok());
    }

    #[test]
    fn parse_workflow_ast_rejects_deep_step_nesting() {
        let yaml = build_nested_repeat_workflow(usize::from(MAX_AST_DEPTH).saturating_add(1));
        assert_eq!(
            parse_workflow_ast(&yaml),
            Err(YamlError::NestingTooDeep {
                depth: MAX_AST_DEPTH.saturating_add(1),
                max: MAX_AST_DEPTH,
            })
        );
    }

    #[test]
    fn parse_workflow_ast_accepts_step_nesting_at_cap() {
        let yaml = build_nested_repeat_workflow(usize::from(MAX_AST_DEPTH));
        assert!(parse_workflow_ast(&yaml).is_ok());
    }
}
