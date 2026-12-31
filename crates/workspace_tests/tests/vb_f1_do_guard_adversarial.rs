#![forbid(unsafe_code)]

use vb_compile::{CompileError, compile_workflow};
use vb_core::SlotIdx;

fn yaml(steps: &str) -> String {
    format!(
        "version: velvet-ballistics/v1\nname: guards\nwhen: {{ manual: {{}} }}\nsteps:\n{steps}"
    )
}

fn expect_err(yaml: &str, expected: CompileError) -> Result<(), String> {
    match compile_workflow(yaml.as_bytes()) {
        Ok(_) => Err(format!("expected {:?}, got Ok", expected)),
        Err(errors) => {
            for err in errors.0.iter() {
                if *err == expected {
                    return Ok(());
                }
            }
            Err(format!("expected {:?}, got {:?}", expected, errors.0))
        }
    }
}

fn assert_literal_input(yaml: &str, literal: i64) -> Result<(), String> {
    use vb_core::CompiledNodeKind as K;
    let plan = compile_workflow(yaml.as_bytes())
        .map_err(|e| format!("{e:?}"))?
        .to_parts();
    let input = plan
        .nodes
        .iter()
        .find_map(|n| match n.kind {
            K::Do { input, .. } => Some(input),
            _ => None,
        })
        .ok_or("missing action")?;
    let constant = plan.nodes.iter().find_map(|n| match n.kind {
        K::SetConst { value } if n.output.slot() == Some(input) => {
            plan.constants.get(value.as_usize())
        }
        _ => None,
    });
    if constant != Some(&vb_core::ConstValue::I64(literal)) {
        return Err(format!(
            "expected literal {literal} at {input:?}, got {constant:?}"
        ));
    }
    Ok(())
}

#[test]
fn numeric_input_one_is_not_a_self_reference() -> Result<(), String> {
    let y = yaml(
        "  - id: seed\n    set: { output: x, value: \"42\" }\n  - id: g\n    do: { action: \"1\", input: \"1\" }\n    if: \"true\"\n  - id: end\n    finish: { result: \"$seed\" }",
    );
    assert_literal_input(&y, 1)
}

#[test]
fn numeric_input_two_is_not_a_forward_reference() -> Result<(), String> {
    let y = yaml(
        "  - id: seed\n    set: { output: x, value: \"42\" }\n  - id: consumer\n    do: { action: \"2\", input: \"2\" }\n  - id: g\n    do: { action: \"1\", input: \"$seed\" }\n    if: \"true\"\n  - id: end\n    finish: { result: \"$seed\" }",
    );
    assert_literal_input(&y, 2)
}

#[test]
fn required_finish_mixed_case() -> Result<(), String> {
    let y = yaml(
        "  - id: seed\n    set: { output: x, value: \"42\" }\n  - id: g\n    do: { action: \"1\", input: \"$seed\" }\n    if: \"true\"\n  - id: last\n    do: { action: \"2\", input: \"$seed\" }",
    );
    expect_err(&y, CompileError::LastStepMustFinish)
}

#[test]
fn nested_scoped_lexical_read() -> Result<(), String> {
    let y = yaml(
        "  - id: seed\n    set: { output: x, value: \"42\" }\n  - id: g\n    do: { action: \"1\", input: \"$seed\" }\n    if: \"true\"\n  - id: bounded_repeat\n    repeat:\n      max_attempts: 2\n      steps:\n        - id: nested\n          do: { action: \"2\", input: \"$g\" }\n  - id: end\n    finish: { result: \"$seed\" }",
    );
    expect_err(
        &y,
        CompileError::PossiblySkippedReference {
            slot: SlotIdx::new(1),
            consumer: "do.input",
        },
    )
}
