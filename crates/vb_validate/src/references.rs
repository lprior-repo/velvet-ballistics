#![forbid(unsafe_code)]

use crate::{ValidationError, ValidationResult};
use std::collections::HashSet;

pub fn validate_references(workflow: &WorkflowRefs) -> ValidationResult<()> {
    let tables = RefTables::build(workflow);
    for reference in &workflow.references {
        validate_single_reference(reference, &tables)?;
    }
    Ok(())
}

pub struct RefTables {
    inputs: HashSet<String>,
    vars: HashSet<String>,
    secrets: HashSet<String>,
    step_ids: Vec<String>,
    step_ids_set: HashSet<String>,
}

impl RefTables {
    pub fn build(workflow: &WorkflowRefs) -> Self {
        Self::from_slices(
            &workflow.inputs,
            &workflow.vars,
            &workflow.secrets,
            &workflow.step_ids,
        )
    }

    pub fn from_slices(
        inputs: &[String],
        vars: &[String],
        secrets: &[String],
        step_ids: &[String],
    ) -> Self {
        let step_ids_vec = step_ids.to_vec();
        let step_ids_set = string_set(step_ids);
        Self {
            inputs: string_set(inputs),
            vars: string_set(vars),
            secrets: string_set(secrets),
            step_ids: step_ids_vec,
            step_ids_set,
        }
    }

    pub fn contains_input(&self, name: &str) -> bool {
        self.inputs.contains(name)
    }

    pub fn contains_var(&self, name: &str) -> bool {
        self.vars.contains(name)
    }

    pub fn contains_secret(&self, name: &str) -> bool {
        self.secrets.contains(name)
    }

    pub fn contains_step_id(&self, name: &str) -> bool {
        self.step_ids_set.contains(name)
    }

    pub fn step_index(&self, step_id: &str) -> Option<usize> {
        self.step_ids.iter().position(|id| id == step_id)
    }
}

fn string_set(names: &[String]) -> HashSet<String> {
    let mut set = HashSet::with_capacity(names.len());
    for name in names {
        set.insert(name.clone());
    }
    set
}

pub fn validate_single_reference(reference: &str, tables: &RefTables) -> ValidationResult<()> {
    validate_single_reference_with_context(reference, tables, None)
}

pub fn validate_single_reference_with_context(
    reference: &str,
    tables: &RefTables,
    current_step_index: Option<usize>,
) -> ValidationResult<()> {
    let Some(body) = reference.strip_prefix('$') else {
        return Ok(());
    };
    let Some((root, tail)) = body.split_once('.') else {
        return validate_bare_reference(reference, body);
    };
    validate_rooted_reference(reference, root, tail, tables, current_step_index)
}

fn validate_bare_reference(reference: &str, body: &str) -> ValidationResult<()> {
    if matches!(body, "now" | "random") {
        Err(ValidationError::DirectRuntimeReference)
    } else {
        Err(ValidationError::UnknownReference {
            reference: reference.to_owned(),
        })
    }
}

fn validate_rooted_reference(
    reference: &str,
    root: &str,
    tail: &str,
    tables: &RefTables,
    current_step_index: Option<usize>,
) -> ValidationResult<()> {
    match root {
        "input" => validate_declared(reference, tail, "input", &tables.inputs),
        "var" | "vars" => validate_declared(reference, tail, "var", &tables.vars),
        "secrets" => validate_declared(reference, tail, "secrets", &tables.secrets),
        "runtime" => Err(ValidationError::DirectRuntimeReference),
        "step" | "steps" => validate_step_reference(reference, tail, tables, current_step_index),
        _ => Err(ValidationError::UnknownReference {
            reference: reference.to_owned(),
        }),
    }
}

pub fn parse_step_reference(reference: &str) -> Option<(&str, &str)> {
    let body = reference.strip_prefix('$')?;
    let (root, tail) = body.split_once('.')?;
    if !matches!(root, "step" | "steps") {
        return None;
    }
    let (step_id, field) = tail.split_once('.')?;
    if step_id.is_empty() || has_empty_segment(field) {
        return None;
    }
    Some((step_id, field))
}

fn validate_step_reference(
    reference: &str,
    tail: &str,
    tables: &RefTables,
    current_step_index: Option<usize>,
) -> ValidationResult<()> {
    if has_empty_segment(tail) {
        return Err(ValidationError::UnknownReference {
            reference: reference.to_owned(),
        });
    }
    let name = reference_name(tail);
    if let Some(step_idx) = tables.step_index(name) {
        match current_step_index {
            Some(current_idx) => {
                if step_idx >= current_idx {
                    Err(ValidationError::FutureReference {
                        reference: reference.to_owned(),
                    })
                } else {
                    Ok(())
                }
            }
            None => Ok(()),
        }
    } else {
        Err(ValidationError::UnknownReference {
            reference: reference.to_owned(),
        })
    }
}

fn validate_declared(
    reference: &str,
    tail: &str,
    kind: &str,
    names: &HashSet<String>,
) -> ValidationResult<()> {
    if has_empty_segment(tail) {
        return Err(ValidationError::UnknownReference {
            reference: reference.to_owned(),
        });
    }
    let name = reference_name(tail);
    if names.contains(name) {
        Ok(())
    } else if kind == "secrets" {
        Err(ValidationError::SecretNotDeclared {
            secret: name.to_owned(),
        })
    } else {
        Err(ValidationError::UnknownReference {
            reference: reference.to_owned(),
        })
    }
}

fn has_empty_segment(tail: &str) -> bool {
    tail.split('.').any(str::is_empty)
}

fn reference_name(tail: &str) -> &str {
    match tail.split_once('.') {
        Some((name, _)) => name,
        None => tail,
    }
}

#[derive(Debug, Clone, Default)]
pub struct WorkflowRefs {
    pub inputs: Vec<String>,
    pub vars: Vec<String>,
    pub secrets: Vec<String>,
    pub step_ids: Vec<String>,
    pub references: Vec<String>,
}

#[cfg(test)]
#[path = "references/tests.rs"]
mod tests;
