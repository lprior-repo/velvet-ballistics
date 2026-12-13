#![forbid(unsafe_code)]

pub(crate) use crate::references::{RefTables, WorkflowRefs};
use crate::{ValidationError, ValidationResult};

pub(crate) fn validate_references(workflow: &WorkflowRefs) -> ValidationResult<()> {
    let tables = RefTables::build(workflow);
    for reference in &workflow.references {
        validate_single_reference(reference, &tables)?;
    }
    Ok(())
}

pub(crate) fn validate_single_reference(
    reference: &str,
    tables: &RefTables,
) -> ValidationResult<()> {
    match crate::references::validate_single_reference_with_context(reference, tables, Some(0)) {
        Err(ValidationError::SecretNotDeclared { .. }) => Err(ValidationError::UnknownReference {
            reference: reference.to_owned(),
        }),
        result => result,
    }
}
