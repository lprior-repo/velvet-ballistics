#![forbid(unsafe_code)]

use crate::ast::WorkflowAst;
use crate::{CompileError, CompileErrors};
use vb_validate::references::{RefTables, validate_single_reference_with_context};

#[path = "references_collect.rs"]
mod collect;

use collect::{
    build_ref_tables, collect_references_from_expression_entries, collect_references_from_steps,
    collect_references_from_value_entries, collect_references_from_values,
};

pub(crate) fn validate_workflow_ast(ast: &WorkflowAst) -> Result<(), CompileErrors> {
    let tables = build_ref_tables(ast);
    let mut errors = Vec::new();
    collect_references_from_value_entries(&ast.inputs, &tables, &mut errors, None);
    collect_references_from_value_entries(&ast.vars, &tables, &mut errors, None);
    collect_references_from_expression_entries(&ast.result, &tables, &mut errors, None);
    collect_references_from_values(&ast.examples, &tables, &mut errors, None);
    collect_references_from_steps(&ast.steps, &tables, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CompileErrors(errors))
    }
}

fn validate_compile_reference(
    reference: &str,
    tables: &RefTables,
    step_index: Option<usize>,
) -> Result<(), CompileError> {
    let Some(body) = reference.strip_prefix('$') else {
        return Ok(());
    };
    let Some((root, tail)) = body.split_once('.') else {
        return validate_single_reference_with_context(reference, tables, step_index)
            .map_err(|e| map_validation_error(reference, &e));
    };
    if matches!(root, "slot" | "slots") {
        return validate_slot_reference(reference, root, tail);
    }
    if let Some(error) = check_accessor_path(reference, root, tail, tables) {
        return Err(error);
    }
    validate_single_reference_with_context(reference, tables, step_index)
        .map_err(|e| map_validation_error(reference, &e))
}

fn validate_slot_reference(reference: &str, root: &str, tail: &str) -> Result<(), CompileError> {
    let (slot, path) = match tail.split_once('.') {
        Some((slot, path)) => (slot, Some(path)),
        None => (tail, None),
    };
    if slot.parse::<u16>().is_err() {
        return Err(CompileError::UnknownReferenceName {
            kind: "slot",
            reference: Box::from(reference),
            name: Box::from(slot),
        });
    }
    if let Some(path) = path {
        if numeric_accessor_path(path) {
            return Ok(());
        }
        let accessor_root = format!("{root}.{slot}");
        return Err(CompileError::UnsupportedAccessorReference {
            reference: Box::from(reference),
            root: Box::from(accessor_root),
            path: Box::from(path),
        });
    }
    Ok(())
}

fn numeric_accessor_path(path: &str) -> bool {
    let mut saw_segment = false;
    for segment in path.split('.') {
        if segment.is_empty() {
            return false;
        }
        if segment.parse::<u32>().is_err() {
            return false;
        }
        saw_segment = true;
    }
    saw_segment
}

fn check_accessor_path(
    reference: &str,
    root: &str,
    tail: &str,
    tables: &RefTables,
) -> Option<CompileError> {
    #[allow(clippy::question_mark)]
    let Some((name, path)) = tail.split_once('.') else {
        return None;
    };
    let is_declared = match root {
        "input" => tables.contains_input(name),
        "var" | "vars" => tables.contains_var(name),
        "secrets" => tables.contains_secret(name),
        _ => return None,
    };
    if is_declared {
        let accessor_root = format!("{root}.{name}");
        return Some(CompileError::UnsupportedAccessorReference {
            reference: Box::from(reference),
            root: Box::from(accessor_root),
            path: Box::from(path),
        });
    }
    None
}

fn map_validation_error(reference: &str, error: &vb_validate::ValidationError) -> CompileError {
    match error {
        vb_validate::ValidationError::SecretNotDeclared { secret } => {
            CompileError::UnknownReferenceName {
                kind: "secrets",
                reference: Box::from(reference),
                name: Box::from(secret.as_str()),
            }
        }
        vb_validate::ValidationError::UnknownReference { .. } => {
            let Some(body) = reference.strip_prefix('$') else {
                return CompileError::UnknownReferenceRoot {
                    reference: Box::from(reference),
                    root: Box::from(reference),
                };
            };
            let Some((root, tail)) = body.split_once('.') else {
                return CompileError::UnknownReferenceRoot {
                    reference: Box::from(reference),
                    root: Box::from(body),
                };
            };
            let name = match tail.split_once('.') {
                Some((name, _)) => name,
                None => tail,
            };
            let kind = match root {
                "input" => "input",
                "var" | "vars" => "var",
                "secrets" => "secrets",
                "step" | "steps" => "step",
                _ => {
                    return CompileError::UnknownReferenceRoot {
                        reference: Box::from(reference),
                        root: Box::from(root),
                    };
                }
            };
            CompileError::UnknownReferenceName {
                kind,
                reference: Box::from(reference),
                name: Box::from(name),
            }
        }
        _ => CompileError::IllegalReference {
            reference: Box::from(reference),
        },
    }
}

#[cfg(test)]
#[path = "references/tests.rs"]
mod tests;
