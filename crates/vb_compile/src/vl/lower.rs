//! Build the existing checked source representation without emitting YAML.
use super::{Check, CompiledWorkflow, NAMES, expression};
use crate::{
    AuthorEntry, AuthorValue, InputField, ScalarValue, StepAst, StepPrimitive, TriggerAst,
    WorkflowSource, WorkflowSourceParts,
};

fn input(name: &str) -> InputField {
    InputField {
        key: name.into(),
        value: AuthorValue::Mapping(vec![AuthorEntry {
            key: "is".into(),
            value: AuthorValue::Text("boolean".into()),
        }]),
    }
}

fn step(id: &str, primitive: StepPrimitive) -> StepAst {
    StepAst {
        id: id.into(),
        name: None,
        condition: None,
        primitive,
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }
}

pub(super) fn lower(clauses: &[u8]) -> Check<CompiledWorkflow> {
    let set = StepPrimitive::Set {
        output: "answer".into(),
        value: expression(clauses),
    };
    let finish = StepPrimitive::Finish {
        result: ScalarValue::String("answer".into()),
    };
    let source = WorkflowSource::new(WorkflowSourceParts {
        // Preserve the engine's internal schema identity for the existing lowerer.
        version: "velvet-ballistics/v1".into(),
        name: "qa_gate".into(),
        trigger: TriggerAst::Manual,
        inputs: NAMES.into_iter().map(input).collect(),
        vars: vec![],
        secrets: vec![],
        steps: vec![step("decide", set), step("done", finish)],
        result: None,
        examples: vec![],
    });
    crate::compile_source(&source).map_err(|e| format!("E_COMPILE {e:?}"))
}
