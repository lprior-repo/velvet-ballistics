use super::*;

#[test]
fn malformed_suspension_field_context() -> Result<(), String> {
    let cases = [
        (
            false,
            "$alias",
            "bad",
            "ask.prompt",
            "integer string or slot reference",
            false,
        ),
        (
            false,
            "$alias",
            "",
            "ask.prompt",
            "field shape error: ask.prompt expected non-empty string or integer scalar",
            true,
        ),
        (
            false,
            "$steps.clock",
            "bad",
            "ask.timeout",
            "integer string or slot reference",
            false,
        ),
        (
            false,
            "$steps.clock",
            "",
            "ask.timeout",
            "field shape error: ask.timeout expected string or integer scalar",
            true,
        ),
        (
            true,
            "$alias",
            "bad",
            "wait.event",
            "integer string or slot reference",
            false,
        ),
        (
            true,
            "$alias",
            "",
            "event",
            "wait.event must be non-empty",
            true,
        ),
        (
            true,
            "$steps.clock",
            "bad",
            "wait.timeout",
            "integer string or slot reference",
            false,
        ),
        (
            true,
            "$steps.clock",
            "",
            "wait.timeout",
            "field shape error: wait.timeout expected string or integer scalar",
            true,
        ),
    ];
    for (wait, old, text, field, expected, is_empty) in cases.iter() {
        let base = if *wait {
            derive_wait(SOURCE)
        } else {
            SOURCE.to_owned()
        };
        let modified = base.replace(old, text);
        if *is_empty {
            expect_err(
                &modified,
                CompileError::CanonicalYaml {
                    category: "field_shape",
                    message: Box::from(*expected),
                },
            )?;
        } else {
            expect_err(
                &modified,
                CompileError::StepFieldShape {
                    step: 2,
                    field,
                    expected,
                },
            )?;
        }
    }
    Ok(())
}
