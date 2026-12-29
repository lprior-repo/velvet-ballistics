#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_compile::{CompileError, CompileErrors, compile_workflow};
use vb_core::workflow::{NodeContinuation, NodeOutput};
use vb_core::{
    CompiledNodeKind, ConstIdx, ConstValue, SlotIdx, StepIdx, diagnostic::is_registered_symbolic,
    diagnostic::symbolic_to_numeric,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn manual_workflow(steps: &str) -> String {
    format!("version: velvet-ballistics/v1\nname: coverage\nwhen:\n  manual: {{}}\nsteps:\n{steps}")
}

fn compile_errors(source: &str) -> TestResult<Vec<CompileError>> {
    match compile_workflow(source.as_bytes()) {
        Ok(_) => Err(format!("expected rejection for:\n{source}").into()),
        Err(CompileErrors(errors)) => Ok(errors),
    }
}

#[test]
fn minimal_manual_workflow_compiles_to_single_named_step() -> TestResult {
    let source = manual_workflow("  - id: done\n    finish:\n      result: 0\n");
    let compiled = compile_workflow(source.as_bytes())
        .map_err(|errors| format!("minimal manual workflow rejected: {errors:?}"))?;
    // One source step materializes its literal before finishing under the same name.
    let literal = StepIdx::new(0);
    let finish = StepIdx::new(1);
    let result = SlotIdx::new(0);
    let value = ConstIdx::new(0);
    try_assert_eq!(compiled.node_count(), 2)?;
    try_assert_eq!(compiled.step_name(literal), Some("done"))?;
    try_assert_eq!(compiled.step_name(finish), Some("done"))?;
    let set = compiled.node(literal).ok_or("missing literal")?;
    let end = compiled.node(finish).ok_or("missing finish")?;
    try_assert_eq!(set.kind, CompiledNodeKind::SetConst { value })?;
    try_assert_eq!(compiled.constant(value), Some(&ConstValue::I64(0)))?;
    try_assert_eq!(set.output, NodeOutput::Slot(result))?;
    try_assert_eq!(set.routing.next, NodeContinuation::Step(finish))?;
    try_assert_eq!(end.kind, CompiledNodeKind::Finish { result })?;
    try_assert_eq!(end.routing.next, NodeContinuation::End)?;
    Ok(())
}

#[test]
fn ipc_is_not_a_yaml_trigger_and_is_rejected_at_compile() -> TestResult {
    let source = "version: velvet-ballistics/v1\nname: coverage\nwhen:\n  ipc: {}\nsteps:\n  - id: done\n    finish:\n      result: 0\n";
    let errors = compile_errors(source)?;
    match errors.as_slice() {
        [
            CompileError::CanonicalYaml {
                category: "forbidden_feature",
                message,
            },
        ] => {
            try_assert_eq!(message.as_ref(), "unsupported trigger: ipc")?;
        }
        other => return Err(format!("expected a forbidden IPC trigger, got {other:?}").into()),
    }
    Ok(())
}

#[test]
fn yaml_1_1_ambiguous_plain_booleans_rejected_at_compile() -> TestResult {
    for scalar in ["yes", "No", "on", "OFF", "y", "n"] {
        let source = manual_workflow(&format!(
            "  - id: seed\n    set: {{output: x, value: {scalar}}}\n  - id: done\n    finish:\n      result: 0\n"
        ));
        let errors = compile_errors(&source)?;
        match errors.as_slice() {
            [CompileError::CanonicalYaml { category, message }] => {
                try_assert_eq!(*category, "forbidden_feature", "scalar {scalar}")?;
                ensure!(
                    message.contains(scalar),
                    "message for {scalar} must name the scalar: {message}"
                )?;
            }
            other => {
                return Err(
                    format!("scalar {scalar}: expected CanonicalYaml, got {other:?}").into(),
                );
            }
        }
    }
    Ok(())
}

#[test]
fn quoted_ambiguous_boolean_is_accepted_as_string_at_compile() -> TestResult {
    let source = manual_workflow("  - id: 'yes'\n    finish:\n      result: 0\n");
    let compiled = compile_workflow(source.as_bytes())
        .map_err(|errors| format!("quoted 'yes' rejected: {errors:?}"))?;
    try_assert_eq!(compiled.step_name(StepIdx::new(0)), Some("yes"))?;
    Ok(())
}

#[test]
fn missing_step_primitive_rejected_with_exact_code_and_message() -> TestResult {
    let source = manual_workflow(
        "  - id: seed\n    set: {output: x, value: '1'}\n  - id: orphan\n  - id: done\n    finish:\n      result: 0\n",
    );
    let errors = compile_errors(&source)?;
    match errors.as_slice() {
        [
            error @ CompileError::CanonicalYaml {
                category: "missing_field",
                message,
            },
        ] => {
            try_assert_eq!(message.as_ref(), "missing required field: step primitive")?;
            try_assert_eq!(error.code().to_string(), "MISSING_REQUIRED_FIELD")?;
        }
        other => return Err(format!("expected a missing primitive, got {other:?}").into()),
    }
    Ok(())
}

#[test]
fn every_rejection_carries_registered_code_and_nonempty_message() -> TestResult {
    let sources = [
        manual_workflow("  - id: seed\n    set: {output: x, value: yes}\n  - id: done\n    finish:\n      result: 0\n"),
        manual_workflow("  - id: orphan\n"),
        "version: velvet-ballistics/v1\nname: coverage\nwhen:\n  ipc: {}\nsteps:\n  - id: done\n    finish:\n      result: 0\n".to_owned(),
    ];
    for source in &sources {
        let errors = compile_errors(source)?;
        ensure!(!errors.is_empty(), "empty rejection for {source}")?;
        for error in errors {
            let code = error.code().to_string();
            ensure!(is_registered_symbolic(&code), "unregistered code {code}")?;
            ensure!(
                symbolic_to_numeric(&code).is_some(),
                "no numeric code for {code}"
            )?;
            ensure!(!error.to_string().is_empty(), "empty message for {code}")?;
        }
    }
    Ok(())
}
