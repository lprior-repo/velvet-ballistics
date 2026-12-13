#![forbid(unsafe_code)]
#![allow(dead_code)]

use vb_compile::{ScalarValue, StepAst, StepPrimitive, TriggerAst, WorkflowSource};
use vb_yaml::yaml_ast::types::WorkflowSourceParts;

pub(crate) fn ask_source(prompt: &str, timeout: Option<&str>) -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_ask_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![
            StepAst {
                id: "ask_1".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Ask {
                    prompt: prompt.to_string(),
                    timeout: timeout.map(|s| s.to_string()),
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

pub(crate) fn set_source(output: &str, value: &str) -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_set_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![StepAst {
            id: "set_1".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Set {
                output: output.to_string(),
                value: value.to_string(),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }],
        result: None,
        examples: vec![],
    })
}

pub(crate) fn finish_source_string(result: &str) -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_finish_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![StepAst {
            id: "finish_1".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Finish {
                result: ScalarValue::String(result.to_string()),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }],
        result: None,
        examples: vec![],
    })
}

pub(crate) fn finish_source_integer(value: i64) -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_finish_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![StepAst {
            id: "finish_1".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Finish {
                result: ScalarValue::Integer(value),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }],
        result: None,
        examples: vec![],
    })
}

pub(crate) fn set_finish_source() -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_set_finish_workflow".to_string(),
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

pub(crate) fn empty_source() -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_empty_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![],
        result: None,
        examples: vec![],
    })
}

pub(crate) fn named_source(name: &str, steps: Vec<StepAst>) -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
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

pub(crate) fn triggered_source(trigger: TriggerAst, steps: Vec<StepAst>) -> WorkflowSource {
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_workflow".to_string(),
        trigger,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps,
        result: None,
        examples: vec![],
    })
}

pub(crate) fn versioned_source(version: &str, name: &str, steps: Vec<StepAst>) -> WorkflowSource {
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
