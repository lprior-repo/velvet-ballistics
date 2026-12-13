#[cfg(test)]
use crate::ValidationError;
#[cfg(test)]
use crate::references::{
    RefTables, WorkflowRefs, parse_step_reference, validate_references, validate_single_reference,
    validate_single_reference_with_context,
};

fn make_tables(inputs: &[&str], vars: &[&str], secrets: &[&str], step_ids: &[&str]) -> RefTables {
    RefTables {
        inputs: string_set(
            &inputs
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<String>>(),
        ),
        vars: string_set(&vars.iter().map(|s| s.to_string()).collect::<Vec<String>>()),
        secrets: string_set(
            &secrets
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<String>>(),
        ),
        step_ids: step_ids
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<String>>(),
        step_ids_set: string_set(
            &step_ids
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<String>>(),
        ),
    }
}

fn string_set(names: &[String]) -> std::collections::HashSet<String> {
    names.iter().cloned().collect()
}

#[test]
fn accepts_declared_input_reference() {
    let tables = make_tables(&["user"], &[], &[], &[]);
    assert_eq!(validate_single_reference("$input.user", &tables), Ok(()));
}

#[test]
fn rejects_unknown_input_reference() {
    let tables = make_tables(&["user"], &[], &[], &[]);
    assert!(matches!(
        validate_single_reference("$input.missing", &tables),
        Err(ValidationError::UnknownReference { .. })
    ));
}

#[test]
fn accepts_declared_var_reference() {
    let tables = make_tables(&[], &["count"], &[], &[]);
    assert_eq!(validate_single_reference("$vars.count", &tables), Ok(()));
}

#[test]
fn accepts_declared_secret_reference() {
    let tables = make_tables(&[], &[], &["token"], &[]);
    assert_eq!(validate_single_reference("$secrets.token", &tables), Ok(()));
}

#[test]
fn rejects_runtime_reference() {
    let tables = make_tables(&[], &[], &[], &[]);
    assert!(matches!(
        validate_single_reference("$runtime.now", &tables),
        Err(ValidationError::DirectRuntimeReference)
    ));
}

#[test]
fn rejects_bare_now_reference() {
    let tables = make_tables(&[], &[], &[], &[]);
    assert!(matches!(
        validate_single_reference("$now", &tables),
        Err(ValidationError::DirectRuntimeReference)
    ));
}

#[test]
fn rejects_bare_random_reference() {
    let tables = make_tables(&[], &[], &[], &[]);
    assert!(matches!(
        validate_single_reference("$random", &tables),
        Err(ValidationError::DirectRuntimeReference)
    ));
}

#[test]
fn rejects_unknown_root() {
    let tables = make_tables(&[], &[], &[], &[]);
    assert!(matches!(
        validate_single_reference("$env.HOME", &tables),
        Err(ValidationError::UnknownReference { .. })
    ));
}

#[test]
fn step_reference_allowed_without_context() {
    let tables = make_tables(&[], &[], &[], &["build"]);
    assert_eq!(
        validate_single_reference("$steps.build.result", &tables),
        Ok(())
    );
}

#[test]
fn rejects_unknown_step_reference() {
    let tables = make_tables(&[], &[], &[], &["build"]);
    assert!(matches!(
        validate_single_reference("$steps.missing.result", &tables),
        Err(ValidationError::UnknownReference { .. })
    ));
}

#[test]
fn full_validation_accepts_valid_workflow() {
    let workflow = WorkflowRefs {
        inputs: vec!["user".to_owned()],
        vars: vec!["count".to_owned()],
        secrets: vec!["token".to_owned()],
        step_ids: vec!["step1".to_owned(), "done".to_owned()],
        references: vec![
            "$input.user".to_owned(),
            "$vars.count".to_owned(),
            "$secrets.token".to_owned(),
        ],
    };
    assert_eq!(validate_references(&workflow), Ok(()));
}

#[test]
fn full_validation_rejects_unknown_reference() {
    let workflow = WorkflowRefs {
        inputs: vec!["user".to_owned()],
        vars: vec![],
        secrets: vec![],
        step_ids: vec!["done".to_owned()],
        references: vec!["$input.user".to_owned(), "$input.missing".to_owned()],
    };
    assert!(matches!(
        validate_references(&workflow),
        Err(ValidationError::UnknownReference { .. })
    ));
}

#[test]
fn validate_references_accepts_valid_forward_references() {
    let workflow = WorkflowRefs {
        inputs: vec!["user".to_owned()],
        vars: vec!["count".to_owned()],
        secrets: vec!["token".to_owned()],
        step_ids: vec!["done".to_owned()],
        references: vec![
            "$input.user".to_owned(),
            "$vars.count".to_owned(),
            "$secrets.token".to_owned(),
        ],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_references_accepts_step_reference_at_workflow_level() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec!["build".to_owned()],
        references: vec!["$steps.build.result".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Ok(()));
}

#[test]
fn validate_references_rejects_unknown_input_reference_exact() {
    let workflow = WorkflowRefs {
        inputs: vec!["user".to_owned()],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$input.nonexistent".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(
        result,
        Err(ValidationError::UnknownReference {
            reference: "$input.nonexistent".to_owned(),
        })
    );
}

#[test]
fn validate_references_rejects_runtime_reference_exact() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$runtime.memory".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Err(ValidationError::DirectRuntimeReference));
}

#[test]
fn validate_references_rejects_bare_now_exact() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$now".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Err(ValidationError::DirectRuntimeReference));
}

#[test]
fn validate_references_rejects_unknown_root_exact() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$env.HOME".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(
        result,
        Err(ValidationError::UnknownReference {
            reference: "$env.HOME".to_owned(),
        })
    );
}

#[test]
fn validate_references_accepts_var_alias() {
    let tables = make_tables(&[], &["count"], &[], &[]);
    let result = validate_single_reference("$var.count", &tables);
    assert_eq!(result, Ok(()));
}

#[test]
fn undeclared_secret_reference_uses_secret_specific_diagnostic() {
    let workflow = WorkflowRefs {
        references: vec!["$secrets.api_key".to_owned()],
        ..WorkflowRefs::default()
    };
    let expected = ValidationError::SecretNotDeclared {
        secret: "api_key".to_owned(),
    };
    assert_eq!(validate_references(&workflow), Err(expected.clone()));
    let diagnostic = crate::diagnostic::diagnostic_from_error(&expected);
    assert_eq!(diagnostic.numeric_code.code(), 0x0203);
    assert_eq!(diagnostic.code.as_str(), "SECRET_NOT_DECLARED");
    assert_eq!(diagnostic.message.as_ref(), "secret not declared: api_key");
}

#[test]
fn malformed_secret_references_keep_unknown_reference_classification() {
    let tables = make_tables(&[], &[], &[], &[]);
    for reference in ["$secrets", "$secrets.", "$secrets..value"] {
        assert_eq!(
            validate_single_reference(reference, &tables),
            Err(ValidationError::UnknownReference {
                reference: reference.to_owned()
            })
        );
    }
}

#[test]
fn adversarial_step_reference_allowed_at_workflow_level() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec!["build".to_owned()],
        references: vec!["$steps.build.result".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Ok(()));
}

#[test]
fn adversarial_future_reference_to_nonexistent_step_is_rejected_as_unknown() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec!["build".to_owned()],
        references: vec!["$steps.ghost.output".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(
        result,
        Err(ValidationError::UnknownReference {
            reference: "$steps.ghost.output".to_owned(),
        })
    );
}

#[test]
fn adversarial_runtime_reference_via_dollar_runtime_is_rejected() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$runtime.memory".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Err(ValidationError::DirectRuntimeReference));
}

#[test]
fn adversarial_bare_dollar_now_is_rejected_as_runtime() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$now".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Err(ValidationError::DirectRuntimeReference));
}

#[test]
fn adversarial_bare_dollar_random_is_rejected_as_runtime() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$random".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Err(ValidationError::DirectRuntimeReference));
}

#[test]
fn adversarial_unknown_root_dollar_env_is_rejected() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        step_ids: vec![],
        references: vec!["$env.HOME".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(
        result,
        Err(ValidationError::UnknownReference {
            reference: "$env.HOME".to_owned(),
        })
    );
}

#[test]
fn adversarial_mixed_valid_and_invalid_references_fails_on_first_invalid() {
    let workflow = WorkflowRefs {
        inputs: vec!["user".to_owned()],
        vars: vec!["count".to_owned()],
        secrets: vec!["token".to_owned()],
        step_ids: vec!["done".to_owned()],
        references: vec![
            "$input.user".to_owned(),
            "$vars.count".to_owned(),
            "$secrets.token".to_owned(),
            "$input.ghost".to_owned(),
        ],
    };
    let result = validate_references(&workflow);
    assert_eq!(
        result,
        Err(ValidationError::UnknownReference {
            reference: "$input.ghost".to_owned(),
        })
    );
}

#[test]
fn adversarial_step_reference_without_field_allowed_without_context() {
    let tables = make_tables(&[], &[], &[], &["build"]);
    let result = validate_single_reference("$steps.build", &tables);
    assert_eq!(result, Ok(()));
}

#[test]
fn adversarial_non_dollar_prefixed_reference_passes_silently() {
    let tables = make_tables(&[], &[], &[], &[]);
    let result = validate_single_reference("just_text", &tables);
    assert_eq!(result, Ok(()));
}

#[test]
fn adversarial_declared_secret_reference_is_accepted() {
    let workflow = WorkflowRefs {
        inputs: vec![],
        vars: vec![],
        secrets: vec!["api_key".to_owned()],
        step_ids: vec!["done".to_owned()],
        references: vec!["$secrets.api_key".to_owned()],
    };
    let result = validate_references(&workflow);
    assert_eq!(result, Ok(()));
}

#[test]
fn adversarial_var_reference_using_vars_root_is_accepted() {
    let tables = make_tables(&[], &["count"], &[], &[]);
    let result = validate_single_reference("$vars.count", &tables);
    assert_eq!(result, Ok(()));
}

#[test]
fn adversarial_var_reference_using_var_singular_root_is_accepted() {
    let tables = make_tables(&[], &["count"], &[], &[]);
    let result = validate_single_reference("$var.count", &tables);
    assert_eq!(result, Ok(()));
}

#[test]
fn adversarial_step_reference_to_nonexistent_step_without_dot_is_unknown() {
    let tables = make_tables(&[], &[], &[], &["build"]);
    let result = validate_single_reference("$steps.ghost", &tables);
    assert_eq!(
        result,
        Err(ValidationError::UnknownReference {
            reference: "$steps.ghost".to_owned(),
        })
    );
}

#[test]
fn adversarial_unknown_bare_dollar_word_is_rejected() {
    let tables = make_tables(&[], &[], &[], &[]);
    let result = validate_single_reference("$something", &tables);
    assert_eq!(
        result,
        Err(ValidationError::UnknownReference {
            reference: "$something".to_owned(),
        })
    );
}

#[test]
fn parse_step_reference_parses_valid_step_reference() {
    assert_eq!(
        parse_step_reference("$steps.build.output"),
        Some(("build", "output"))
    );
    assert_eq!(
        parse_step_reference("$step.build.output"),
        Some(("build", "output"))
    );
    assert_eq!(parse_step_reference("$steps.build"), None);
    assert_eq!(parse_step_reference("$input.user"), None);
    assert_eq!(parse_step_reference("steps.build.output"), None);
}

#[test]
fn prior_step_reference_allowed_with_context() {
    let tables = make_tables(&[], &[], &[], &["step1", "step2", "step3"]);
    let result = validate_single_reference_with_context("$steps.step1.output", &tables, Some(2));
    assert_eq!(result, Ok(()));
}

#[test]
fn future_step_reference_rejected_with_context() {
    let tables = make_tables(&[], &[], &[], &["step1", "step2", "step3"]);
    let result = validate_single_reference_with_context("$steps.step3.output", &tables, Some(1));
    assert!(matches!(
        result,
        Err(ValidationError::FutureReference { .. })
    ));
}

#[test]
fn same_step_reference_rejected_with_context() {
    let tables = make_tables(&[], &[], &[], &["step1", "step2", "step3"]);
    let result = validate_single_reference_with_context("$steps.step2.output", &tables, Some(1));
    assert!(matches!(
        result,
        Err(ValidationError::FutureReference { .. })
    ));
}

#[test]
fn step_reference_allowed_without_context_via_workflow_validation() {
    let tables = make_tables(&[], &[], &[], &["build"]);
    let result = validate_single_reference("$steps.build.output", &tables);
    assert_eq!(result, Ok(()));
}

#[test]
fn workflow_constructor_preserves_names_and_step_order() {
    let workflow = WorkflowRefs {
        inputs: vec!["user".to_owned()],
        vars: vec!["count".to_owned()],
        secrets: vec!["token".to_owned()],
        step_ids: vec!["second".to_owned(), "first".to_owned(), "second".to_owned()],
        references: vec![],
    };
    let tables = RefTables::build(&workflow);
    assert!(tables.contains_input("user"));
    assert!(!tables.contains_input("count"));
    assert!(tables.contains_var("count"));
    assert!(!tables.contains_var("token"));
    assert!(tables.contains_secret("token"));
    assert!(!tables.contains_secret("user"));
    assert!(tables.contains_step_id("second"));
    assert_eq!(tables.step_index("second"), Some(0));
    assert_eq!(tables.step_index("first"), Some(1));
    assert_eq!(tables.step_index("missing"), None);
    assert_eq!(
        validate_single_reference_with_context("$steps.second.result", &tables, Some(1)),
        Ok(())
    );
    assert_eq!(
        validate_single_reference_with_context("$steps.first.result", &tables, Some(1)),
        Err(ValidationError::FutureReference {
            reference: "$steps.first.result".to_owned(),
        })
    );
}

#[test]
fn reference_table_constructors_keep_owned_names() {
    let mut workflow = WorkflowRefs {
        inputs: vec!["user".to_owned()],
        vars: vec!["count".to_owned()],
        secrets: vec!["token".to_owned()],
        step_ids: vec!["done".to_owned()],
        references: vec![],
    };
    let built = RefTables::build(&workflow);
    let sliced = RefTables::from_slices(
        &workflow.inputs,
        &workflow.vars,
        &workflow.secrets,
        &workflow.step_ids,
    );
    workflow.inputs.clear();
    workflow.vars.clear();
    workflow.secrets.clear();
    workflow.step_ids.clear();
    for tables in [&built, &sliced] {
        assert!(tables.contains_input("user"));
        assert!(tables.contains_var("count"));
        assert!(tables.contains_secret("token"));
        assert!(tables.contains_step_id("done"));
        assert_eq!(tables.step_index("done"), Some(0));
        assert_eq!(validate_single_reference("$input.user", tables), Ok(()));
        assert_eq!(
            validate_single_reference("$input.missing", tables),
            Err(ValidationError::UnknownReference {
                reference: "$input.missing".to_owned(),
            })
        );
    }
}

#[test]
fn malformed_trailing_or_double_dot_references_are_rejected() {
    let tables = make_tables(&["user"], &["count"], &["token"], &["step1", "step2"]);
    for reference in [
        "$input.user.",
        "$input.user..name",
        "$vars.count.",
        "$vars.count..value",
        "$secrets.token.",
        "$secrets.token..raw",
        "$secrets.undeclared.",
        "$steps.step1.",
        "$steps.step1..output",
    ] {
        assert_eq!(
            validate_single_reference(reference, &tables),
            Err(ValidationError::UnknownReference {
                reference: reference.to_owned(),
            }),
            "expected UnknownReference for malformed reference {reference}"
        );
        assert_eq!(
            validate_single_reference_with_context(reference, &tables, Some(1)),
            Err(ValidationError::UnknownReference {
                reference: reference.to_owned(),
            }),
            "expected UnknownReference with step context for malformed reference {reference}"
        );
    }
}

#[test]
fn parse_step_reference_rejects_empty_segments() {
    assert_eq!(parse_step_reference("$steps..output"), None);
    assert_eq!(parse_step_reference("$steps.build."), None);
    assert_eq!(parse_step_reference("$steps.build..output"), None);
    assert_eq!(parse_step_reference("$steps.."), None);
    assert_eq!(
        parse_step_reference("$steps.build.nested.field"),
        Some(("build", "nested.field"))
    );
}
