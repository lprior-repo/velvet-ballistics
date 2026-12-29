use super::*;

pub(super) const CONTRACT_TAXONOMY_CASES: [(&str, &str, ExpectedCompileError); 8] = [
    (
        "empty_steps",
        "version: velvet-ballistics/v1\nname: empty\nwhen:\n  manual: {}\nsteps: []\n",
        ExpectedCompileError::EmptySteps,
    ),
    (
        "finish_conflicts_with_top_level_result",
        "version: velvet-ballistics/v1\nname: result_case\nwhen:\n  manual: {}\nsteps:\n  - id: done\n    finish:\n      result: 0\nresult:\n  ok: true\n",
        ExpectedCompileError::StepFieldShape {
            step: 0,
            field: "finish",
            expected: "either finish or a top-level result mapping",
        },
    ),
    (
        "duplicate_step_id",
        "  - id: same\n    set:\n      output: first\n      value: \"1\"\n  - id: same\n    finish:\n      result: first\n",
        ExpectedCompileError::DuplicateStepId("same"),
    ),
    (
        "duplicate_output",
        "  - id: first\n    set:\n      output: value\n      value: \"1\"\n  - id: second\n    set:\n      output: value\n      value: \"2\"\n  - id: done\n    finish:\n      result: value\n",
        ExpectedCompileError::DuplicateOutputName("value"),
    ),
    (
        "unknown_output",
        "  - id: first\n    set:\n      output: value\n      value: \"1\"\n  - id: done\n    finish:\n      result: missing\n",
        ExpectedCompileError::UnknownOutputName("missing"),
    ),
    (
        "set_value_shape",
        "  - id: first\n    set:\n      output: value\n      value: not-an-integer\n  - id: done\n    finish:\n      result: value\n",
        ExpectedCompileError::ExpressionUnknownIdentifier {
            expression: "not-an-integer",
            index: 4,
            identifier: "an",
        },
    ),
    (
        "repeat_max_attempts_shape",
        "  - id: retry\n    repeat:\n      max_attempts: 0\n      steps: []\n  - id: done\n    finish:\n      result: 0\n",
        ExpectedCompileError::StepFieldShape {
            step: 0,
            field: "repeat.max_attempts",
            expected: "a value of at least 1 (got 0)",
        },
    ),
    (
        "action_id_out_of_range",
        "  - id: probe\n    do: {action: '65536', input: '1'}\n  - id: done\n    finish: {result: 0}\n",
        ExpectedCompileError::StepFieldShape {
            step: 0,
            field: "action",
            expected: "numeric action ID (u16)",
        },
    ),
];

// Canonical finish operands are literals. Only the raw AST accepts an explicit answer slot.
#[test]
fn contract_taxonomy_distinguishes_raw_slots_from_finish_literals() -> Result<(), String> {
    let compiler = YamlCompiler::default();
    let raw = |slot: u32| {
        workflow_yaml(&format!(
            "  - id: probe\n    ask: {{prompt: 1, answer: {slot}}}\n  - id: done\n    finish: {{result: 0}}\n"
        ))
    };
    compiler
        .parse_ast(raw(65_535).as_bytes())
        .map_err(|e| format_compile_errors(&e))?;
    let errors = compiler
        .parse_ast(raw(65_536).as_bytes())
        .err()
        .ok_or_else(|| String::from("out-of-range answer slot was accepted"))?;
    check_assert_eq!(errors.0.len(), 1);
    assert_expected_compile_error(
        "slot_index_out_of_range",
        first_compile_error(&errors)?,
        ExpectedCompileError::SlotIndexOutOfRange { value: 65_536 },
    )?;
    for api in PUBLIC_API_PATHS {
        let workflow =
            compile_steps_with_api("  - id: done\n    finish:\n      result: 65536\n", *api)?;
        check_assert_eq!(workflow.input_slots().len(), 0);
        let parts = workflow.to_parts();
        check_assert_eq!(parts.nodes.len(), 2);
        check_assert_eq!(parts.slot_count, 1);
        check_assert_eq!(parts.constants.len(), 1);
        assert_set_const_node(
            &parts.nodes,
            &parts.constants,
            0,
            Some(0),
            Some(1),
            0,
            65_536,
        )?;
        assert_finish_node(&parts.nodes, 1, 0)?;
    }
    Ok(())
}
