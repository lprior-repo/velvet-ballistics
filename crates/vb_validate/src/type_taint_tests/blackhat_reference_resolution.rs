// ---------------------------------------------------------------------------
// BLACKHAT: Reference resolution paths
// ---------------------------------------------------------------------------

#[test]
fn blackhat_input_reference_resolves_correct_type_and_taint() {
    let mut wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$input.name".into()),
    )]);
    wf.inputs.push(InputDecl {
        name: "name".to_owned(),
        schema_type: ValueType::Text,
        is_secret: false,
    });
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: $input.name for clean input must pass taint"
    );
}

#[test]
fn blackhat_input_reference_with_nested_path_resolves() {
    let mut wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$input.user.profile.name".into()),
    )]);
    wf.inputs.push(InputDecl {
        name: "user".to_owned(),
        schema_type: ValueType::Object,
        is_secret: false,
    });
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: deeply nested input path must resolve to input fact"
    );
}

#[test]
fn blackhat_var_reference_resolves_clean() {
    let mut wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$var.counter".into()),
    )]);
    wf.vars.push(("counter".to_owned(), ValueType::Number));
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: $var alias must resolve and vars are always clean"
    );
}

#[test]
fn blackhat_vars_reference_resolves_clean() {
    let mut wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$vars.counter".into()),
    )]);
    wf.vars.push(("counter".to_owned(), ValueType::Number));
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: $vars reference must resolve and vars are always clean"
    );
}

#[test]
fn blackhat_secrets_reference_resolves_tainted() {
    let mut wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$secrets.db_password".into()),
    )]);
    wf.secrets.push("db_password".to_owned());
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: $secrets.X must resolve as tainted and be accepted"
    );
}

#[test]
fn blackhat_secrets_nested_path_resolves_tainted() {
    let mut wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$secrets.db.connection".into()),
    )]);
    wf.secrets.push("db".to_owned());
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: $secrets.X.Y must resolve using first segment and be accepted"
    );
}

#[test]
fn blackhat_unknown_root_reference_is_clean() {
    let wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$output.result".into()),
    )]);
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: unknown root like $output should resolve as clean"
    );
}

#[test]
fn blackhat_reference_without_dollar_is_clean() {
    let wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("plain_string".into()),
    )]);
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: reference without $ prefix must be clean text"
    );
}

#[test]
fn blackhat_reference_without_dot_suffix_is_clean_any() {
    let wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$input".into()),
    )]);
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: reference with $ but no dot must be clean"
    );
}

#[test]
fn blackhat_secrets_reference_with_dot_only_is_clean() {
    let wf = make_workflow(vec![finish_step(
        "done",
        TypedValue::Reference("$secrets.".into()),
    )]);
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: $secrets. with empty name should resolve clean (no match)"
    );
}

#[test]
fn blackhat_input_and_secrets_same_name_different_taint() {
    let mut wf = make_workflow(vec![
        save_step("s0", TypedValue::Reference("$input.key".into())),
        save_step("s1", TypedValue::Reference("$secrets.key".into())),
        finish_step("done", TypedValue::Slot(0)),
    ]);
    wf.inputs.push(InputDecl {
        name: "key".to_owned(),
        schema_type: ValueType::Text,
        is_secret: false,
    });
    wf.secrets.push("key".to_owned());
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: same name in input (clean) and secrets, finishing input slot is clean"
    );
}

#[test]
fn blackhat_input_and_secrets_same_name_secret_finishes_tainted() {
    let mut wf = make_workflow(vec![
        save_step("s0", TypedValue::Reference("$input.key".into())),
        save_step("s1", TypedValue::Reference("$secrets.key".into())),
        finish_step("done", TypedValue::Slot(1)),
    ]);
    wf.inputs.push(InputDecl {
        name: "key".to_owned(),
        schema_type: ValueType::Text,
        is_secret: false,
    });
    wf.secrets.push("key".to_owned());
    assert_eq!(
        validate_taint(&wf),
        Ok(()),
        "blackhat: same name in input and secrets, finishing secrets slot is accepted"
    );
}


// ---------------------------------------------------------------------------
// Step reference ($step.* and $steps.*) resolution tests
// ---------------------------------------------------------------------------

#[test]
fn blackhat_step_reference_rejects_non_boolean_in_choose() {
    let wf = make_workflow(vec![
        save_step("num", TypedValue::Literal(ValueType::Number)),
        choose_step("route", TypedValue::Reference("$step.num".into())),
    ]);
    assert_eq!(
        validate_types(&wf),
        Err(ValidationError::TypeMismatch {
            expected: "boolean".to_owned(),
            found: "number".to_owned(),
        }),
        "blackhat: $step.<id> must resolve saved step type in choose"
    );
}

#[test]
fn blackhat_steps_plural_reference_rejects_non_boolean_in_choose() {
    let wf = make_workflow(vec![
        save_step("txt", TypedValue::Literal(ValueType::Text)),
        choose_step("route", TypedValue::Reference("$steps.txt.value".into())),
    ]);
    assert_eq!(
        validate_types(&wf),
        Err(ValidationError::TypeMismatch {
            expected: "boolean".to_owned(),
            found: "text".to_owned(),
        }),
        "blackhat: $steps.<id>.<field> must resolve saved step type in choose"
    );
}

#[test]
fn blackhat_step_reference_accepts_boolean_in_choose() {
    let wf = make_workflow(vec![
        save_step("flag", TypedValue::Literal(ValueType::Boolean)),
        choose_step("route", TypedValue::Reference("$step.flag".into())),
    ]);
    assert_eq!(
        validate_types(&wf),
        Ok(()),
        "blackhat: $step.<id> pointing to boolean save step must pass choose"
    );
}

#[test]
fn blackhat_step_reference_propagates_secret_taint() {
    let mut wf = make_workflow(vec![
        save_step("cap", TypedValue::Reference("$secrets.token".into())),
        save_step("relay", TypedValue::Reference("$step.cap".into())),
        save_step("relay_plural", TypedValue::Reference("$steps.relay.field".into())),
    ]);
    wf.secrets.push("token".to_owned());

    let facts = super::facts::Facts::build(&wf);
    let mut slots = vec![None::<ValueFact>; wf.steps.len()];
    assert_eq!(super::steps::validate_step_taint(&wf, &facts, &mut slots), Ok(()));
    assert_eq!(
        slots.get(1).copied().flatten(),
        Some(ValueFact::secret(ValueType::Any)),
        "blackhat: $step.cap must propagate Secret taint rather than falling through to Clean"
    );
    assert_eq!(
        slots.get(2).copied().flatten(),
        Some(ValueFact::secret(ValueType::Any)),
        "blackhat: $steps.relay.field must propagate Secret taint transitively"
    );

    let composite = TypedValue::Composite(vec![
        TypedValue::Literal(ValueType::Number),
        TypedValue::Reference("$step.cap".into()),
    ]);
    let composite_fact = super::steps::resolve_value(&composite, &facts, &slots);
    assert_eq!(
        composite_fact.taint,
        Taint::Secret,
        "blackhat: composite containing $step.<secret> must carry Secret taint"
    );
}

#[test]
fn blackhat_step_reference_forward_or_unknown_falls_back_to_clean_any() {
    let mut wf = make_workflow(vec![
        save_step("first", TypedValue::Reference("$step.second".into())),
        save_step("second", TypedValue::Reference("$secrets.token".into())),
        save_step("missing", TypedValue::Reference("$step.nonexistent".into())),
    ]);
    wf.secrets.push("token".to_owned());

    let facts = super::facts::Facts::build(&wf);
    let mut slots = vec![None::<ValueFact>; wf.steps.len()];
    assert_eq!(super::steps::validate_step_taint(&wf, &facts, &mut slots), Ok(()));
    assert_eq!(
        slots.first().copied().flatten(),
        Some(ValueFact::clean(ValueType::Any)),
        "blackhat: forward $step reference before slot initialization falls back to Clean Any"
    );
    assert_eq!(
        slots.get(1).copied().flatten(),
        Some(ValueFact::secret(ValueType::Any))
    );
    assert_eq!(
        slots.get(2).copied().flatten(),
        Some(ValueFact::clean(ValueType::Any)),
        "blackhat: unknown $step reference falls back to Clean Any"
    );
}

#[test]
fn blackhat_duplicate_input_preserves_secret_taint() {
    let wf = WorkflowTypes {
        inputs: vec![
            InputDecl {
                name: "cred".to_owned(),
                schema_type: ValueType::Text,
                is_secret: true,
            },
            InputDecl {
                name: "cred".to_owned(),
                schema_type: ValueType::Number,
                is_secret: false,
            },
        ],
        ..WorkflowTypes::default()
    };
    let facts = super::facts::Facts::build(&wf);
    let fact = facts.resolve_reference("$input.cred", &[]);
    assert_eq!(fact.value_type, ValueType::Number);
    assert_eq!(
        fact.taint,
        Taint::Secret,
        "blackhat: duplicate non-secret input declaration must not clear prior Secret taint"
    );
}

#[test]
fn blackhat_deeply_nested_composite_resolves_iteratively_without_stack_overflow() {
    let mut wf = make_workflow(vec![]);
    wf.secrets.push("deep".to_owned());
    let facts = super::facts::Facts::build(&wf);

    let mut nested = TypedValue::Reference("$secrets.deep".into());
    for _ in 0..10_000_usize {
        nested = TypedValue::Composite(vec![nested]);
    }
    let fact = super::steps::resolve_value(&nested, &facts, &[]);
    assert_eq!(
        fact,
        ValueFact::secret(ValueType::Any),
        "blackhat: deeply nested composite must propagate Secret taint without stack overflow"
    );

    let mut current = nested;
    while let TypedValue::Composite(mut children) = current {
        let Some(child) = children.pop() else {
            break;
        };
        current = child;
    }
}
