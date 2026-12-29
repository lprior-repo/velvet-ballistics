#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::{CompileError, compile_workflow};

const HEADER: &str = "version: velvet-ballistics/v1\nname: refusals\nwhen: {manual: {}}\n";

fn for_each_with_handler(at_once: u32) -> String {
    format!(
        "{HEADER}inputs:\n  items: {{is: list, of: any, max: 4}}\nsteps:\n  - id: seed\n    set: {{output: base, value: '1'}}\n  - id: outer\n    for_each:\n      input: '$input.items'\n      variable: entry\n      at_once: {at_once}\n      steps:\n        - id: leaf\n          do: {{action: '0', input: '$entry'}}\n    on_error: {{handler: done}}\n  - id: done\n    finish: {{result: base}}\n"
    )
}

#[test]
fn guard_on_the_last_step_is_refused_at_compile_time() -> Result<(), Box<dyn std::error::Error>> {
    let source = format!(
        "{HEADER}steps:\n  - id: seed\n    set: {{output: answer, value: '42'}}\n  - id: done\n    if: 'false'\n    finish: {{result: answer}}\n"
    );
    let Err(errors) = compile_workflow(source.as_bytes()) else {
        return Err("a guard on the last step must be refused".into());
    };
    check_condition!(
        matches!(
            errors.0.first(),
            Some(CompileError::StepFieldShape { field: "if", .. })
        ),
        "wrong refusal: {:?}",
        errors.0
    );
    Ok(())
}

#[test]
fn finish_nested_beside_a_top_level_result_is_refused() -> Result<(), Box<dyn std::error::Error>> {
    let source = format!(
        "{HEADER}steps:\n  - id: seed\n    set: {{output: answer, value: '42'}}\n  - id: loop\n    repeat:\n      max_attempts: 1\n      steps:\n        - id: early\n          if: 'true'\n          finish: {{result: answer}}\nresult:\n  ok: true\n"
    );
    let Err(errors) = compile_workflow(source.as_bytes()) else {
        return Err("a nested finish beside a top-level result must be refused".into());
    };
    check_condition!(
        matches!(
            errors.0.first(),
            Some(CompileError::StepFieldShape {
                field: "finish",
                ..
            })
        ),
        "wrong refusal: {:?}",
        errors.0
    );
    Ok(())
}

#[test]
fn for_each_error_handler_is_allowed_at_every_at_once() {
    for at_once in [1, 2] {
        let source = for_each_with_handler(at_once);
        assert!(
            compile_workflow(source.as_bytes()).is_ok(),
            "on_error on for_each must compile at at_once {at_once}"
        );
    }
}

#[test]
fn at_once_above_the_fanout_limit_is_refused_not_lowered() -> Result<(), Box<dyn std::error::Error>>
{
    let source = for_each_with_handler(1000);
    let Err(errors) = compile_workflow(source.as_bytes()) else {
        return Err("at_once 1000 must be refused, not lowered to the fanout limit".into());
    };
    check_condition!(
        matches!(
            errors.0.first(),
            Some(CompileError::StepFieldShape {
                field: "for_each.at_once",
                ..
            })
        ),
        "wrong refusal: {:?}",
        errors.0
    );
    Ok(())
}
