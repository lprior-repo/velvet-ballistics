use proptest::prelude::*;
use vb_compile::canonical_digest_part05;
use vb_compile::{ScalarValue, StepAst, StepPrimitive, TriggerAst, WorkflowSource};
use vb_yaml::yaml_ast::types::WorkflowSourceParts;

fn variable_strategy() -> impl Strategy<Value = String> {
    "[a-zA-Z_][a-zA-Z0-9_]{0,31}"
}

fn input_strategy() -> impl Strategy<Value = String> {
    "[a-zA-Z][a-zA-Z0-9_.]{0,31}"
}

fn at_once_strategy() -> impl Strategy<Value = Option<u32>> {
    prop::option::of(0u32..=8)
}

fn set_step_strategy() -> impl Strategy<Value = StepAst> {
    ("[a-zA-Z_][a-zA-Z0-9_]{0,15}", "[a-zA-Z0-9_ .]{0,31}").prop_map(|(output, value)| StepAst {
        id: "s".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set { output, value },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    })
}

fn finish_step_strategy() -> impl Strategy<Value = StepAst> {
    any::<i64>().prop_map(|value| StepAst {
        id: "f".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Finish {
            result: ScalarValue::Integer(value),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    })
}

fn body_steps_strategy() -> impl Strategy<Value = Vec<StepAst>> {
    prop::collection::vec(
        prop_oneof![set_step_strategy(), finish_step_strategy()],
        0..=5,
    )
}

fn build_foreach_source(
    version: &str,
    name: &str,
    variable: String,
    input: String,
    at_once: Option<u32>,
    body: Vec<StepAst>,
) -> WorkflowSource {
    let steps = vec![StepAst {
        id: "step1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::ForEach {
            variable,
            input,
            at_once,
            body,
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    WorkflowSource::new(WorkflowSourceParts {
        version: version.to_string(),
        name: name.to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps,
        result: None,
        examples: vec![],
    })
}

proptest! {
    #[test]
    fn proptest_foreach_input_variation_changes_digest(
        variable in variable_strategy(),
        input_a in input_strategy(),
        input_b in input_strategy(),
        at_once in at_once_strategy(),
        body in body_steps_strategy(),
    ) {
        prop_assume!(input_a != input_b);

        let source_a = build_foreach_source(
            "v1", "test", variable.clone(), input_a, at_once, body.clone(),
        );
        let source_b = build_foreach_source(
            "v1", "test", variable, input_b, at_once, body,
        );

        let digest_a = canonical_digest_part05(&source_a);
        let digest_b = canonical_digest_part05(&source_b);

        prop_assert_ne!(digest_a, digest_b,
            "Changing ForEach.input must change the digest");
    }
}

proptest! {
    #[test]
    fn proptest_foreach_at_once_variation_changes_digest(
        variable in variable_strategy(),
        input in input_strategy(),
        at_once_a in at_once_strategy(),
        body in body_steps_strategy(),
    ) {
        let at_once_b = match at_once_a {
            None | Some(1) => Some(2),
            Some(_) => None,
        };

        let source_a = build_foreach_source(
            "v1", "test", variable.clone(), input.clone(), at_once_a, body.clone(),
        );
        let source_b = build_foreach_source(
            "v1", "test", variable, input, at_once_b, body,
        );

        let digest_a = canonical_digest_part05(&source_a);
        let digest_b = canonical_digest_part05(&source_b);

        prop_assert_ne!(digest_a, digest_b,
            "Changing ForEach.at_once must change the digest");
    }
}

proptest! {
    #[test]
    fn proptest_foreach_variable_variation_changes_digest(
        variable_a in variable_strategy(),
        variable_b in variable_strategy(),
        input in input_strategy(),
        at_once in at_once_strategy(),
        body in body_steps_strategy(),
    ) {
        prop_assume!(variable_a != variable_b);

        let source_a = build_foreach_source(
            "v1", "test", variable_a, input.clone(), at_once, body.clone(),
        );
        let source_b = build_foreach_source(
            "v1", "test", variable_b, input, at_once, body,
        );

        let digest_a = canonical_digest_part05(&source_a);
        let digest_b = canonical_digest_part05(&source_b);

        prop_assert_ne!(digest_a, digest_b,
            "Changing ForEach.variable must change the digest");
    }
}

proptest! {
    #[test]
    fn proptest_foreach_body_variation_changes_digest(
        variable in variable_strategy(),
        input in input_strategy(),
        at_once in at_once_strategy(),
        body_a in body_steps_strategy(),
        body_b in body_steps_strategy(),
    ) {
        prop_assume!(body_a != body_b);

        let source_a = build_foreach_source(
            "v1", "test", variable.clone(), input.clone(), at_once, body_a,
        );
        let source_b = build_foreach_source(
            "v1", "test", variable, input, at_once, body_b,
        );

        let digest_a = canonical_digest_part05(&source_a);
        let digest_b = canonical_digest_part05(&source_b);

        prop_assert_ne!(digest_a, digest_b,
            "Changing ForEach.body must change the digest");
    }
}

proptest! {
    #[test]
    fn proptest_foreach_digest_deterministic(
        variable in variable_strategy(),
        input in input_strategy(),
        at_once in at_once_strategy(),
        body in body_steps_strategy(),
    ) {
        let source = build_foreach_source(
            "v1", "test", variable, input, at_once, body,
        );

        let digests: Vec<_> = (0..5)
            .map(|_| canonical_digest_part05(&source))
            .collect();

        let Some(first) = digests.first() else {
            prop_assert!(false, "digests must be non-empty");
            return Ok(());
        };
        for (i, d) in digests.iter().enumerate().skip(1) {
            prop_assert_eq!(first, d,
                "Compilation {} produced different digest than compilation 1", i.saturating_add(1));
        }
    }
}

proptest! {
    #[test]
    fn proptest_foreach_nonregression_set_finish(
        set_steps in prop::collection::vec(set_step_strategy(), 1..=5),
    ) {
        let steps: Vec<StepAst> = set_steps;
        let source = WorkflowSource::new(WorkflowSourceParts {
            version: "v1".to_string(),
            name: "test".to_string(),
            trigger: TriggerAst::Manual,
            inputs: vec![],
            vars: vec![],
            secrets: vec![],
            steps,
            result: None,
            examples: vec![],
        });

        let d1 = canonical_digest_part05(&source);
        let d2 = canonical_digest_part05(&source);
        prop_assert_eq!(d1, d2, "Set/Finish digests must remain deterministic");

    }

    #[test]
    fn proptest_foreach_nonregression_set_sensitivity(
        output_a in "[a-zA-Z_][a-zA-Z0-9_]{0,15}",
        output_b in "[a-zA-Z_][a-zA-Z0-9_]{0,15}",
        value in "[a-zA-Z0-9_ .]{0,31}",
    ) {
        prop_assume!(output_a != output_b);

        let step_a = StepAst {
            id: "s".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Set { output: output_a.clone(), value: value.clone() },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        };
        let step_b = StepAst {
            id: "s".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Set { output: output_b, value },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        };

        let source_a = WorkflowSource::new(WorkflowSourceParts {
            version: "v1".to_string(),
            name: "test".to_string(),
            trigger: TriggerAst::Manual,
            inputs: vec![],
            vars: vec![],
            secrets: vec![],
            steps: vec![step_a],
            result: None,
            examples: vec![],
        });
        let source_b = WorkflowSource::new(WorkflowSourceParts {
            version: "v1".to_string(),
            name: "test".to_string(),
            trigger: TriggerAst::Manual,
            inputs: vec![],
            vars: vec![],
            secrets: vec![],
            steps: vec![step_b],
            result: None,
            examples: vec![],
        });

        let da = canonical_digest_part05(&source_a);
        let db = canonical_digest_part05(&source_b);
        prop_assert_ne!(da, db, "Set output sensitivity must be preserved");
    }
}

fn at_once_equiv_strategy() -> impl Strategy<Value = Option<u32>> {
    prop_oneof![Just(None), Just(Some(1)),]
}

proptest! {
    #[test]
    fn proptest_foreach_at_once_none_some1_equivalence(
        variable in variable_strategy(),
        input in input_strategy(),
        at_once_a in at_once_equiv_strategy(),
        at_once_b in at_once_equiv_strategy(),
        body in body_steps_strategy(),
    ) {
        let source_a = build_foreach_source(
            "v1", "test", variable.clone(), input.clone(), at_once_a, body.clone(),
        );
        let source_b = build_foreach_source(
            "v1", "test", variable, input, at_once_b, body,
        );

        let digest_a = canonical_digest_part05(&source_a);
        let digest_b = canonical_digest_part05(&source_b);

        prop_assert_eq!(digest_a, digest_b,
            "at_once=None and at_once=Some(1) must produce identical digests for any body configuration");
    }
}

fn nested_foreach_step_strategy() -> impl Strategy<Value = StepAst> {
    (variable_strategy(), input_strategy(), at_once_strategy()).prop_map(
        |(variable, input, at_once)| {
            let inner_body = vec![StepAst {
                id: "nested_s".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Set {
                    output: "nested_x".to_string(),
                    value: "1".to_string(),
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            }];
            StepAst {
                id: "nested_outer".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::ForEach {
                    variable,
                    input,
                    at_once,
                    body: inner_body,
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            }
        },
    )
}

proptest! {
    #[test]
    fn proptest_foreach_nested_body_content_changes_outer_digest(
        outer_variable in variable_strategy(),
        outer_input in input_strategy(),
        outer_at_once in at_once_strategy(),
        nested_a in nested_foreach_step_strategy(),
        nested_b in nested_foreach_step_strategy(),
    ) {
        prop_assume!(nested_a != nested_b);

        let source_a = build_foreach_source(
            "v1", "test",
            outer_variable.clone(),
            outer_input.clone(),
            outer_at_once,
            vec![nested_a],
        );
        let source_b = build_foreach_source(
            "v1", "test",
            outer_variable,
            outer_input,
            outer_at_once,
            vec![nested_b],
        );

        let digest_a = canonical_digest_part05(&source_a);
        let digest_b = canonical_digest_part05(&source_b);

        prop_assert_ne!(digest_a, digest_b,
            "Changing nested ForEach content must change outer ForEach digest");
    }
}
