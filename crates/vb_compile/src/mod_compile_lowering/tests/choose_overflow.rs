use super::*;

#[test]
fn choose_width_includes_recursive_primitive_width() {
    let nested_step = crate::StepAst {
        id: "unsupported".to_string(),
        name: None,
        condition: None,
        primitive: crate::StepPrimitive::ForEach {
            variable: "x".to_string(),
            input: "items".to_string(),
            at_once: None,
            body: vec![],
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    };
    let branches = vec![crate::ChooseBranch {
        when: "0".to_string(),
        steps: vec![nested_step],
    }];
    let result = choose_width(&branches);
    assert_eq!(result, Ok(8));
}

#[test]
fn choose_width_body_step_overflow_returns_error() {
    let body = vec![choose_body_set_step("overflow_step", "1")];
    let result = body_width(&body, usize::MAX);
    assert!(
        matches!(
            result,
            Err(crate::CompileError::StepIndexOutOfRange { value }) if value == usize::MAX
        ),
        "body_width must return StepIndexOutOfRange on checked_add overflow, got: {:?}",
        result
    );
}

#[test]
fn add_body_offset_overflow_returns_error() {
    use crate::mod_compile_lowering::part_14::add_body_offset;
    let result = add_body_offset(u16::MAX, 1, 0);
    assert!(
        matches!(
            result,
            Err(ref errors) if errors.0.iter().any(|e| matches!(
                e,
                crate::CompileError::StepIndexOutOfRange { .. }
            ))
        ),
        "add_body_offset must return StepIndexOutOfRange on overflow, got: {:?}",
        result
    );
}

#[test]
fn lower_choose_body_cursor_overflow_returns_error() {
    use crate::mod_compile_lowering::part_14::emit_choose_branch_body;
    let body = vec![
        choose_body_set_step("cursor_a", "1"),
        choose_body_set_step("cursor_b", "2"),
    ];
    let mut builder = crate::SlotCompiler::new();
    let result = emit_choose_branch_body(
        &body,
        vb_core::ids::StepIdx::new(0),
        u16::MAX,
        0,
        vb_core::ids::StepIdx::new(100),
        &mut builder,
    );
    assert!(
        matches!(
            result,
            Err(ref errors) if errors.0.iter().any(|e| matches!(
                e,
                crate::CompileError::StepIndexOutOfRange { .. }
            ))
        ),
        "emit_choose_branch_body must return StepIndexOutOfRange on cursor overflow, got: {:?}",
        result
    );
}
