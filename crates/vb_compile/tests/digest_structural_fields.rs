#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

mod common;
use common::{
    ask_source, empty_source, named_source, set_source, triggered_source, versioned_source,
};
use vb_compile::canonical_digest;
use vb_compile::{ScalarValue, StepAst, StepPrimitive, TriggerAst};

#[test]
fn canonical_digest_produces_valid_digest_when_source_has_no_steps() -> Result<(), String> {
    let source = empty_source();
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "WF-INV-001: source with no steps must produce valid 32-byte digest"
    );
    let all_zero = digest.as_bytes().iter().all(|b| *b == 0);
    check_condition!(
        !all_zero,
        "WF-INV-001: source with no steps must produce non-zero digest"
    );
    Ok(())
}

#[test]
fn canonical_digest_is_deterministic_when_source_has_no_steps() -> Result<(), String> {
    let source = empty_source();
    let d1 = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    let d2 = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        d1,
        d2,
        "WF-INV-001: empty source digest must be deterministic"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_version_differs() -> Result<(), String> {
    let steps = vec![StepAst {
        id: "step_1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Finish {
            result: ScalarValue::String("done".to_string()),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    let source_a = versioned_source("velvet-ballistics/v1", "test", steps.clone());
    let source_b = versioned_source("velvet-ballistics/v2", "test", steps);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-004: different version strings must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_name_differs() -> Result<(), String> {
    let source_a = ask_source("hello", None);
    let steps = vec![
        StepAst {
            id: "ask_1".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Ask {
                prompt: "hello".to_string(),
                timeout: None,
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        },
        StepAst {
            id: "finish_1".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Finish {
                result: ScalarValue::String("done".to_string()),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        },
    ];
    let source_b = named_source("different_workflow_name", steps);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-004: different workflow names must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_trigger_is_manual_vs_webhook()
-> Result<(), String> {
    let steps = vec![StepAst {
        id: "step_1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Finish {
            result: ScalarValue::String("done".to_string()),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    let source_a = triggered_source(TriggerAst::Manual, steps.clone());
    let source_b = triggered_source(TriggerAst::Webhook, steps);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-004: different trigger types (Manual vs Webhook) must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_trigger_schedule_cron_differs()
-> Result<(), String> {
    let steps = vec![StepAst {
        id: "step_1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Finish {
            result: ScalarValue::String("done".to_string()),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    let source_a = triggered_source(
        TriggerAst::Schedule {
            cron: "*/5 * * * *".to_string(),
        },
        steps.clone(),
    );
    let source_b = triggered_source(
        TriggerAst::Schedule {
            cron: "0 0 * * *".to_string(),
        },
        steps,
    );
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-004: different schedule cron expressions must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_trigger_is_manual_vs_event() -> Result<(), String>
{
    let steps = vec![StepAst {
        id: "step_1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Finish {
            result: ScalarValue::String("done".to_string()),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    let source_a = triggered_source(TriggerAst::Manual, steps.clone());
    let source_b = triggered_source(
        TriggerAst::Event {
            event_type: "custom.event".to_string(),
        },
        steps,
    );
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-004: Manual vs Event trigger must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_step_id_differs() -> Result<(), String> {
    use vb_compile::WorkflowSource;
    use vb_yaml::yaml_ast::types::WorkflowSourceParts;
    let steps_a = vec![StepAst {
        id: "step_alpha".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "x".to_string(),
            value: "1".to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    let steps_b = vec![StepAst {
        id: "step_beta".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "x".to_string(),
            value: "1".to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    let source_a = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: steps_a,
        result: None,
        examples: vec![],
    });
    let source_b = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: steps_b,
        result: None,
        examples: vec![],
    });
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "POST-006: different step IDs must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_step_order_differs_ask_set_vs_set_ask()
-> Result<(), String> {
    use vb_compile::WorkflowSource;
    use vb_yaml::yaml_ast::types::WorkflowSourceParts;
    let ask_step = StepAst {
        id: "ask_1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Ask {
            prompt: "hello".to_string(),
            timeout: None,
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let set_step = StepAst {
        id: "set_1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "x".to_string(),
            value: "1".to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let source_a = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![ask_step.clone(), set_step.clone()],
        result: None,
        examples: vec![],
    });
    let source_b = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![set_step, ask_step],
        result: None,
        examples: vec![],
    });
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-002: different step order must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_step_order_differs_within_same_type()
-> Result<(), String> {
    use vb_compile::WorkflowSource;
    use vb_yaml::yaml_ast::types::WorkflowSourceParts;
    let set_a = StepAst {
        id: "set_a".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "a".to_string(),
            value: "1".to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let set_b = StepAst {
        id: "set_b".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: "b".to_string(),
            value: "2".to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let source_a = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![set_a.clone(), set_b.clone()],
        result: None,
        examples: vec![],
    });
    let source_b = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![set_b, set_a],
        result: None,
        examples: vec![],
    });
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-002: reversed step order must produce distinct digest"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_step_is_added() -> Result<(), String> {
    let source_a = set_source("x", "1");
    let source_b = set_finish_source_test();
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "WF-INV-002: adding a step must change the digest"
    );
    Ok(())
}

fn set_finish_source_test() -> vb_compile::WorkflowSource {
    use vb_compile::WorkflowSource;
    use vb_yaml::yaml_ast::types::WorkflowSourceParts;
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_set_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![
            StepAst {
                id: "set_1".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Set {
                    output: "x".to_string(),
                    value: "1".to_string(),
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            },
            StepAst {
                id: "finish_1".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Finish {
                    result: ScalarValue::String("done".to_string()),
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            },
        ],
        result: None,
        examples: vec![],
    })
}
