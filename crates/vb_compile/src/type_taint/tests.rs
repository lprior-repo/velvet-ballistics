use super::validate_workflow_ast;
use crate::ast::{
    AstExpression, AstMapEntry, AstValue, StepAst, StepKindAst, StepPrimitiveAst, TriggerAst,
    WorkflowAst,
};
use crate::expression::{ExpressionLiteral, ParsedExpression};
use crate::{CompileError, YamlCompiler, YamlLimits};
use vb_core::workflow::{NodeContinuation, NodeOutput};
use vb_core::{CompiledNodeKind, CompiledWorkflow, ConstValue, SlotIdx, StepIdx};

fn parse_error(source: &[u8]) -> Result<CompileError, String> {
    match YamlCompiler::default().parse_ast(source) {
        Ok(ast) => Err(format!("parse_ast unexpectedly succeeded: {ast:?}")),
        Err(errors) => errors
            .0
            .into_iter()
            .next()
            .ok_or_else(|| "parse_ast returned empty CompileErrors".to_owned()),
    }
}

fn ensure(condition: bool, message: &'static str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

fn ensure_pair(source: &[u8], check: fn(CompileError) -> Result<(), String>) -> Result<(), String> {
    check(parse_error(source)?)
}

fn compile_workflow(source: &[u8]) -> Result<CompiledWorkflow, String> {
    YamlCompiler::default()
        .compile(source)
        .map_err(|errors| format!("compile unexpectedly failed: {errors}"))
}

fn parse_workflow(source: &[u8]) -> Result<WorkflowAst, String> {
    YamlCompiler::default()
        .parse_ast(source)
        .map_err(|errors| format!("parse_ast unexpectedly failed: {errors}"))
}

#[test]
fn unresolved_reference_is_secret_tainted() {
    let ast = WorkflowAst {
        version: "velvet-ballistics/v1".into(),
        name: "unknown_root".into(),
        trigger: TriggerAst::Manual { mark: None },
        inputs: Vec::new(),
        vars: vec![AstMapEntry {
            name: "value".into(),
            value: AstValue::Reference("$unknown.value".into()),
            mark: None,
        }],
        secrets: Vec::new(),
        result: Vec::new(),
        examples: Vec::new(),
        steps: Vec::new(),
        mark: None,
    };
    let facts = super::Facts::new(&ast);
    let fact = facts.vars.get("value").copied();
    assert_eq!(
        fact.map(|value| value.taint),
        Some(vb_validate::type_taint::Taint::Secret)
    );
}

fn parse_ast_valid(source: &[u8]) -> Result<(), String> {
    let ast = parse_workflow(source)?;
    validate_workflow_ast(&ast).map_err(|e| format!("{e:?}"))
}

fn ensure_value(
    actual: ConstValue,
    expected: ConstValue,
    message: &'static str,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{message}: expected {expected:?}, got {actual:?}"))
    }
}

fn ensure_expression(
    actual: AstExpression,
    expected: AstExpression,
    message: &'static str,
) -> Result<(), String> {
    if actual == expected {
        Ok(())
    } else {
        Err(format!("{message}: expected {expected:?}, got {actual:?}"))
    }
}

fn parsed_reference_expression(reference: &'static str) -> AstExpression {
    AstExpression::Parsed(Box::new(ParsedExpression::Reference(reference.into())))
}

fn parsed_text_expression(value: &'static str) -> AstExpression {
    AstExpression::Parsed(Box::new(ParsedExpression::Literal(
        ExpressionLiteral::Text(value.into()),
    )))
}

fn finish_expression(source: &[u8]) -> Result<AstExpression, String> {
    let ast = parse_workflow(source)?;
    match ast.steps.first().map(|step| &step.kind) {
        Some(StepKindAst::Finish { result }) => Ok(result.clone()),
        Some(kind) => Err(format!("first step was not finish: {kind:?}")),
        None => Err("workflow did not contain a finish step".to_owned()),
    }
}

fn choose_expression(source: &[u8]) -> Result<AstExpression, String> {
    let ast = parse_workflow(source)?;
    match ast.steps.get(1).map(|step| &step.kind) {
        Some(StepKindAst::Choose { condition, .. }) => Ok(condition.clone()),
        Some(kind) => Err(format!("second step was not choose: {kind:?}")),
        None => Err("workflow did not contain a choose step".to_owned()),
    }
}

fn ensure_finish_const_value(source: &[u8], expected: ConstValue) -> Result<(), String> {
    let workflow = compile_workflow(source)?;
    let node = workflow
        .node(StepIdx::new(0))
        .ok_or_else(|| "compiled workflow did not contain step 0".to_owned())?;
    match &node.kind {
        CompiledNodeKind::SetConst { value }
            if node.output == NodeOutput::Slot(SlotIdx::new(0))
                && node.routing.next == NodeContinuation::Step(StepIdx::new(1)) =>
        {
            workflow
                .constant(*value)
                .copied()
                .ok_or_else(|| format!("finish literal referenced missing constant {value:?}"))
                .and_then(|actual| ensure_value(actual, expected, "finish const payload mismatch"))
        }
        kind => Err(format!(
            "finish did not lower to SetConst -> Finish: {kind:?}"
        )),
    }
}

fn initialized_boolean_slot_choose_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: choose_case
when:
  manual: {}
steps:
  - id: flag
    save:
      value: true
  - id: route
    choose:
      condition: true
      on_true: 2
      on_false: 2
  - id: done
    finish:
      result: 0
"#
}

fn literal_boolean_choose_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: choose_case
when:
  manual: {}
steps:
  - id: value
    save:
      value: 1
  - id: route
    choose:
      condition: true
      on_true: 2
      on_false: 2
  - id: done
    finish:
      result: 0
"#
}

fn finish_literal_source(value: &str) -> Vec<u8> {
    format!(
        "version: velvet-ballistics/v1\nname: finish_case\nwhen:\n  manual: {{}}\nsteps:\n  - id: done\n    finish:\n      result: {value}\n"
    )
    .into_bytes()
}

fn ensure_compile_unknown_finish_output(source: &[u8]) -> Result<(), String> {
    match YamlCompiler::default().compile(source) {
        Ok(workflow) => Err(format!("compile unexpectedly succeeded: {workflow:?}")),
        Err(errors) => match errors.0.into_iter().next() {
            Some(CompileError::UnknownOutputName { .. }) => Ok(()),
            Some(error) => Err(format!(
                "compile did not reject finish literal with exact UnknownOutputName: {error}"
            )),
            None => Err("compile returned empty CompileErrors".to_owned()),
        },
    }
}

fn ensure_compile_finish_field_shape(source: &[u8]) -> Result<(), String> {
    match YamlCompiler::default().compile(source) {
        Ok(workflow) => Err(format!("compile unexpectedly succeeded: {workflow:?}")),
        Err(errors) => match errors.0.into_iter().next() {
            Some(CompileError::CanonicalYaml {
                category: "field_shape",
                ..
            }) => Ok(()),
            Some(error) => Err(format!(
                "compile did not reject finish literal with exact field_shape: {error}"
            )),
            None => Err("compile returned empty CompileErrors".to_owned()),
        },
    }
}

fn ensure_choose_type_mismatch(error: CompileError) -> Result<(), String> {
    ensure(
        matches!(
            error,
            CompileError::TypeMismatch {
                field: "choose.condition",
                expected: "boolean",
                found: "number"
            }
        ),
        "choose condition did not use boolean type diagnostic",
    )
}

fn ensure_choose_type_found(
    error: CompileError,
    expected_found: &'static str,
) -> Result<(), String> {
    match error {
        CompileError::TypeMismatch {
            field: "choose.condition",
            expected: "boolean",
            found,
        } if found == expected_found => Ok(()),
        _ => Err(format!(
            "choose condition did not reject {expected_found} with exact type diagnostic"
        )),
    }
}

fn ensure_choose_rejects_type(source: &[u8], expected_found: &'static str) -> Result<(), String> {
    ensure_choose_type_found(parse_error(source)?, expected_found)
}

fn ensure_reference_error(error: CompileError) -> Result<(), String> {
    ensure(
        matches!(
            error,
            CompileError::UnknownReferenceName { kind: "input", .. }
        ),
        "reference error did not preempt type/taint validation",
    )
}

fn ensure_unknown_choose_slot(error: CompileError) -> Result<(), String> {
    ensure(
        matches!(
            error,
            CompileError::UnknownSlotType {
                field: "choose.condition",
                slot: 1
            }
        ),
        "uninitialized choose slot did not use unknown slot diagnostic",
    )
}

fn ensure_unknown_finish_slot(error: CompileError) -> Result<(), String> {
    ensure(
        matches!(
            error,
            CompileError::UnknownSlotType {
                field: "finish.result",
                slot: 0
            }
        ),
        "uninitialized finish slot did not use unknown slot diagnostic",
    )
}

fn ensure_slot_index_out_of_range(error: CompileError) -> Result<(), String> {
    match error {
        CompileError::SlotIndexOutOfRange { value: 65536 } => Ok(()),
        other => Err(format!(
            "slot index overflow did not use exact diagnostic: {other:?}"
        )),
    }
}

fn initialized_slot_condition_source(value: &str) -> Vec<u8> {
    format!(
        "version: velvet-ballistics/v1\nname: choose_case\nwhen:\n  manual: {{}}\nsteps:\n  - id: captured\n    save:\n      value: {value}\n  - id: route\n    choose:\n      condition: true\n      on_true: 2\n      on_false: 2\n  - id: done\n    finish:\n      result: null\n"
    )
    .into_bytes()
}

fn literal_choose_condition_source(condition: &str) -> Vec<u8> {
    format!(
        "version: velvet-ballistics/v1\nname: choose_case\nwhen:\n  manual: {{}}\nsteps:\n  - id: route\n    choose:\n      condition:{condition}\n      on_true: 1\n      on_false: 1\n  - id: done\n    finish:\n      result: 0\n"
    )
    .into_bytes()
}

fn finish_result_fragment_source(result: &str) -> Vec<u8> {
    format!(
        "version: velvet-ballistics/v1\nname: finish_case\nwhen:\n  manual: {{}}\nsteps:\n  - id: done\n    finish:\n      result:{result}\n"
    )
    .into_bytes()
}

fn large_finish_slot_source() -> Vec<u8> {
    let prefix = "version: velvet-ballistics/v1\nname: finish_case\nwhen:\n  manual: {}\nsteps:\n";
    let saves = (0_u32..65_536)
        .map(|index| format!("  - id: pad_{index}\n    save:\n      value: null\n"))
        .collect::<String>();
    format!("{prefix}{saves}  - id: done\n    finish:\n      result: 65536\n").into_bytes()
}

fn secret_tainted_finish_ast() -> WorkflowAst {
    WorkflowAst {
        version: "velvet-ballistics/v1".into(),
        name: "taint_case".into(),
        trigger: TriggerAst::Manual { mark: None },
        inputs: Vec::new(),
        vars: Vec::new(),
        secrets: vec![AstMapEntry {
            name: "token".into(),
            value: "TOKEN".into(),
            mark: None,
        }],
        result: Vec::new(),
        examples: Vec::new(),
        steps: vec![secret_tainted_finish_step()],
        mark: None,
    }
}

fn secret_tainted_finish_step() -> StepAst {
    StepAst {
        id: "done".into(),
        name: None,
        primitive: StepPrimitiveAst::Finish,
        kind: StepKindAst::Finish {
            result: AstExpression::Reference("$secrets.token".into()),
        },
        mark: None,
    }
}

fn nested_secret_list_finish_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: taint_case
when:
  manual: {}
secrets:
  token: TOKEN
steps:
  - id: capture
    save:
      value:
        - $secrets.token
  - id: done
    finish:
      result: 0
"#
}

fn nested_secret_object_finish_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: taint_case
when:
  manual: {}
secrets:
  token: TOKEN
steps:
  - id: capture
    save:
      value:
        token: $secrets.token
  - id: done
    finish:
      result: 0
"#
}

fn clean_input_finish_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: clean_case
when:
  manual: {}
inputs:
  user: text
steps:
  - id: done
    finish:
      result: $input.user
"#
}

fn clean_vars_finish_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: clean_case
when:
  manual: {}
vars:
  label: true
steps:
  - id: done
    finish:
      result: $vars.label
"#
}

fn forward_finish_slot_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: finish_case
when:
  manual: {}
steps:
  - id: build
    save:
      value: 1
  - id: done
    finish:
      result: 1
"#
}

fn reference_preempt_source() -> &'static [u8] {
    br#"version: velvet-ballistics/v1
name: preempt_case
when:
  manual: {}
inputs:
  user: text
examples:
  - name: bad_ref
    value: $input.missing
steps:
  - id: build
    save:
      value: 1
  - id: route
    choose:
      condition: 0
      on_true: 2
      on_false: 2
  - id: done
    finish:
      result: 0
"#
}

fn ensure_forward_finish_slot(error: CompileError) -> Result<(), String> {
    ensure(
        matches!(
            error,
            CompileError::UnknownSlotType {
                field: "finish.result",
                slot: 1
            }
        ),
        "forward finish slot did not use unknown slot diagnostic",
    )
}

fn ensure_supported_scalar_finish_const(value: &str, expected: ConstValue) -> Result<(), String> {
    let source = format!(
        "version: velvet-ballistics/v1\nname: finish_case\nwhen:\n  manual: {{}}\nsteps:\n  - id: build\n    set: {{ output: answer, value: \"{value}\" }}\n  - id: done\n    finish: {{ result: answer }}\n"
    )
    .into_bytes();

    ensure_finish_const_value(&source, expected)
}

fn ensure_supported_scalar_finish_ast(
    value: &str,
    expected: AstValue,
    message: &'static str,
) -> Result<(), String> {
    let source = finish_literal_source(value);

    ensure_expression(
        finish_expression(&source)?,
        AstExpression::Literal(expected),
        message,
    )
}

fn ensure_supported_scalar_finish_asts() -> Result<(), String> {
    ensure_supported_boolean_and_null_finish_asts()?;
    ensure_supported_integer_finish_asts()
}

fn ensure_supported_boolean_and_null_finish_asts() -> Result<(), String> {
    ensure_supported_scalar_finish_ast("null", AstValue::Null, "null literal mismatch")?;
    ensure_supported_scalar_finish_ast("true", AstValue::Bool(true), "true literal mismatch")?;
    ensure_supported_scalar_finish_ast("false", AstValue::Bool(false), "false literal mismatch")
}

fn ensure_supported_integer_finish_asts() -> Result<(), String> {
    ensure_supported_scalar_finish_ast("42", AstValue::I64(42), "positive integer mismatch")?;
    ensure_supported_scalar_finish_ast("-7", AstValue::I64(-7), "negative integer mismatch")
}

#[test]
fn compile_and_parse_ast_reject_non_boolean_choose_condition() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: type_case
when:
  manual: {}
steps:
  - id: build
    save:
      value: 1
  - id: route
    choose:
      condition: 0
      on_true: 2
      on_false: 2
  - id: done
    finish:
      result: 0
"#;

    ensure_pair(source, ensure_choose_type_mismatch)
}

fn with_choose_slot(source: &[u8], slot: u16) -> Result<WorkflowAst, String> {
    let mut ast = parse_workflow(source)?;
    for step in &mut ast.steps {
        if let StepKindAst::Choose { condition, .. } = &mut step.kind {
            *condition = AstExpression::Slot(SlotIdx::new(slot));
            return Ok(ast);
        }
    }
    Err("expected a choose step".to_owned())
}

fn choose_slot_error(source: &[u8], slot: u16) -> Result<CompileError, String> {
    let ast = with_choose_slot(source, slot)?;
    validate_workflow_ast(&ast)
        .err()
        .and_then(|errors| errors.0.into_iter().next())
        .ok_or_else(|| "expected an explicit choose slot error".to_owned())
}

#[test]
fn validator_accepts_initialized_boolean_slot_choose_condition() -> Result<(), String> {
    let source = initialized_boolean_slot_choose_source();
    let numeric = std::str::from_utf8(source)
        .map_err(|error| error.to_string())?
        .replace("condition: true", "condition: 0");
    ensure_pair(numeric.as_bytes(), ensure_choose_type_mismatch)?;
    let ast = with_choose_slot(source, 0)?;
    validate_workflow_ast(&ast).map_err(|e| format!("{e}"))
}

#[test]
fn parse_ast_accepts_boolean_literal_choose_condition() -> Result<(), String> {
    let source = literal_boolean_choose_source();

    ensure_expression(
        choose_expression(source)?,
        AstExpression::Literal(AstValue::Bool(true)),
        "boolean literal AST condition mismatch",
    )
}

#[test]
fn validator_rejects_uninitialized_choose_slot() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: choose_case
when:
  manual: {}
steps:
  - id: route
    choose:
      condition: 1
      on_true: 1
      on_false: 1
  - id: done
    finish:
      result: 0
"#;

    ensure_pair(source, ensure_choose_type_mismatch)?;
    ensure_unknown_choose_slot(choose_slot_error(
        &literal_choose_condition_source(" true"),
        1,
    )?)
}

#[test]
fn parse_ast_rejects_numeric_condition_but_bounds_output_slots() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: choose_case
when:
  manual: {}
steps:
  - id: route
    choose:
      condition: 65536
      on_true: 1
      on_false: 1
  - id: done
    finish:
      result: null
"#;

    ensure_pair(source, ensure_choose_type_mismatch)?;
    let source = b"version: velvet-ballistics/v1\nname: answer_bound\nwhen:\n  manual: {}\nsteps:\n  - id: ask_step\n    ask: {prompt: 0, answer: 65536}\n  - id: done\n    finish: {result: 0}\n";
    ensure_pair(source, ensure_slot_index_out_of_range)
}

// First verify source semantics, then exercise legacy explicit slots on the same AST.
fn with_finish_slot(source: &[u8], slot: u16) -> Result<WorkflowAst, String> {
    let mut ast = parse_workflow(source)?;
    let Some(StepKindAst::Finish { result }) = ast.steps.last_mut().map(|step| &mut step.kind)
    else {
        return Err("missing final finish".to_owned());
    };
    ensure_expression(
        result.clone(),
        AstExpression::Literal(AstValue::I64(i64::from(slot))),
        "source number was not a literal",
    )?;
    *result = AstExpression::Slot(SlotIdx::new(slot));
    Ok(ast)
}

fn missing_slot_error(source: &[u8], slot: u16) -> Result<CompileError, String> {
    let ast = with_finish_slot(source, slot)?;
    validate_workflow_ast(&ast)
        .err()
        .and_then(|errors| errors.0.into_iter().next())
        .ok_or_else(|| "expected an explicit slot error".to_owned())
}

#[test]
fn validator_rejects_missing_explicit_finish_slot() -> Result<(), String> {
    ensure_unknown_finish_slot(missing_slot_error(&finish_literal_source("0"), 0)?)
}

#[test]
fn parse_ast_retains_large_finish_integer_even_at_matching_step_index() -> Result<(), String> {
    let source = large_finish_slot_source();
    let compiler = YamlCompiler::new(YamlLimits {
        max_source_bytes: 4_000_000,
        max_depth: 64,
        max_nodes: 500_000,
        max_sequence_len: 70_000,
        max_mapping_entries: 1_024,
        max_scalar_bytes: 65_536,
    });

    let ast = compiler.parse_ast(&source).map_err(|e| format!("{e}"))?;
    ensure(
        matches!(
            ast.steps.last().map(|step| &step.kind),
            Some(StepKindAst::Finish {
                result: AstExpression::Literal(AstValue::I64(65536))
            })
        ),
        "large finish integer changed",
    )
}

#[test]
fn validator_accepts_secret_tainted_finish_result() -> Result<(), String> {
    let ast = secret_tainted_finish_ast();
    validate_workflow_ast(&ast).map_err(|e| format!("{e:?}"))
}

#[test]
fn compile_and_parse_ast_accept_secret_reference_finish_result_exactly() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: taint_case
when:
  manual: {}
secrets:
  token: TOKEN
steps:
  - id: done
    finish:
      result: $secrets.token
"#;

    parse_ast_valid(source)
}

#[test]
fn validator_accepts_secret_slot_finish_result_exactly() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: taint_case
when:
  manual: {}
secrets:
  token: TOKEN
steps:
  - id: capture
    save:
      value: $secrets.token
  - id: done
    finish:
      result: 0
"#;

    validate_workflow_ast(&with_finish_slot(source, 0)?).map_err(|e| format!("{e}"))
}

#[test]
fn validator_accepts_nested_secret_slot_finish_results() -> Result<(), String> {
    validate_workflow_ast(&with_finish_slot(nested_secret_list_finish_source(), 0)?)
        .map_err(|e| format!("{e}"))?;
    validate_workflow_ast(&with_finish_slot(nested_secret_object_finish_source(), 0)?)
        .map_err(|e| format!("{e}"))
}

#[test]
fn parse_ast_accepts_clean_public_finish_references_exactly() -> Result<(), String> {
    ensure_expression(
        finish_expression(clean_input_finish_source())?,
        parsed_reference_expression("$input.user"),
        "input finish reference was not retained exactly",
    )?;
    ensure_expression(
        finish_expression(clean_vars_finish_source())?,
        parsed_reference_expression("$vars.label"),
        "vars finish reference was not retained exactly",
    )
}

#[test]
fn compile_and_parse_ast_reject_non_boolean_literal_choose_conditions() -> Result<(), String> {
    ensure_choose_rejects_type(&literal_choose_condition_source(" '\"public\"'"), "text")?;
    ensure_choose_rejects_type(&literal_choose_condition_source(" null"), "null")?;
    ensure_choose_rejects_type(&literal_choose_condition_source("\n        - true"), "list")?;
    ensure_choose_rejects_type(
        &literal_choose_condition_source("\n        value: true"),
        "object",
    )
}

#[test]
fn validator_rejects_initialized_non_boolean_slot_conditions() -> Result<(), String> {
    let text_source = initialized_slot_condition_source("public");
    let null_source = initialized_slot_condition_source("null");
    let list_source = initialized_slot_condition_source("[true]");
    let object_source = initialized_slot_condition_source("{ value: true }");

    ensure_choose_type_found(choose_slot_error(&text_source, 0)?, "text")?;
    ensure_choose_type_found(choose_slot_error(&null_source, 0)?, "null")?;
    ensure_choose_type_found(choose_slot_error(&list_source, 0)?, "list")?;
    ensure_choose_type_found(choose_slot_error(&object_source, 0)?, "object")
}

#[test]
fn compile_and_parse_ast_accept_secret_object_finish_result_exactly() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: taint_case
when:
  manual: {}
secrets:
  token: TOKEN
steps:
  - id: done
    finish:
      result:
        token: $secrets.token
"#;

    parse_ast_valid(source)
}

#[test]
fn validator_rejects_explicit_forward_finish_slot() -> Result<(), String> {
    ensure_forward_finish_slot(missing_slot_error(forward_finish_slot_source(), 1)?)
}

#[test]
fn parse_ast_accepts_clean_literal_finish_results() -> Result<(), String> {
    ensure_expression(
        finish_expression(&finish_result_fragment_source(" '\"public\"'"))?,
        parsed_text_expression("public"),
        "text finish literal was not retained exactly",
    )?;
    ensure_expression(
        finish_expression(&finish_result_fragment_source("\n        - public"))?,
        AstExpression::Literal(AstValue::Sequence(vec![AstValue::Text("public".into())])),
        "list finish literal was not retained exactly",
    )?;
    ensure_expression(
        finish_expression(&finish_result_fragment_source("\n        value: public"))?,
        AstExpression::Literal(AstValue::Mapping(vec![AstMapEntry {
            name: "value".into(),
            value: AstValue::Text("public".into()),
            mark: None,
        }])),
        "object finish literal was not retained exactly",
    )
}

#[test]
fn compile_accepts_canonical_set_finish_integer_strings() -> Result<(), String> {
    ensure_supported_scalar_finish_const("42", ConstValue::I64(42))?;
    ensure_supported_scalar_finish_const("-7", ConstValue::I64(-7))
}

#[test]
fn numeric_finish_is_literal_even_when_a_slot_index_would_fit() -> Result<(), String> {
    for number in [0, 1, -1, 65536, i64::MIN, i64::MAX] {
        for token in [number.to_string(), format!("\"{number}\"")] {
            ensure_supported_scalar_finish_ast(
                &token,
                AstValue::I64(number),
                "numeric finish mismatch",
            )?;
        }
    }
    Ok(())
}

#[test]
fn compile_rejects_unsupported_finish_literals_with_exact_error() -> Result<(), String> {
    let text_source = finish_literal_source("'\"public\"'");
    let list_source = finish_literal_source("[public]");
    let object_source = finish_literal_source("{ value: public }");

    ensure_compile_unknown_finish_output(&text_source)?;
    ensure_compile_finish_field_shape(&list_source)?;
    ensure_compile_finish_field_shape(&object_source)
}

#[test]
fn parse_ast_accepts_supported_scalar_finish_literals() -> Result<(), String> {
    ensure_supported_scalar_finish_asts()
}

#[test]
fn reference_errors_preempt_type_taint_errors() -> Result<(), String> {
    ensure_pair(reference_preempt_source(), ensure_reference_error)
}

#[test]
fn type_taint_errors_preempt_control_flow_errors() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: preempt_case
when:
  manual: {}
steps:
  - id: build
    save:
      value: 1
  - id: route
    choose:
      condition: 0
      on_true: 3
      on_false: 2
  - id: done
    finish:
      result: 0
"#;

    ensure_pair(source, ensure_choose_type_mismatch)
}

#[test]
fn type_taint_errors_preempt_backward_branch_errors() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: preempt_case
when:
  manual: {}
steps:
  - id: build
    save:
      value: 1
  - id: route
    choose:
      condition: 0
      on_true: 0
      on_false: 2
  - id: done
    finish:
      result: 0
"#;

    ensure_pair(source, ensure_choose_type_mismatch)
}

#[test]
fn type_taint_errors_preempt_self_branch_errors() -> Result<(), String> {
    let source = br#"version: velvet-ballistics/v1
name: preempt_case
when:
  manual: {}
steps:
  - id: build
    save:
      value: 1
  - id: route
    choose:
      condition: 0
      on_true: 1
      on_false: 2
  - id: done
    finish:
      result: 0
"#;

    ensure_pair(source, ensure_choose_type_mismatch)
}

#[test]
fn taint_propagates_through_vars_run_foreach_collect_and_reduce() -> Result<(), String> {
    let ast = WorkflowAst {
        version: "velvet-ballistics/v1".into(),
        name: "taint_propagation_case".into(),
        trigger: TriggerAst::Manual { mark: None },
        inputs: Vec::new(),
        vars: vec![AstMapEntry {
            name: "leaked".into(),
            value: AstValue::Reference("$secrets.token".into()),
            mark: None,
        }],
        secrets: vec![AstMapEntry {
            name: "token".into(),
            value: "TOKEN".into(),
            mark: None,
        }],
        result: Vec::new(),
        examples: Vec::new(),
        steps: vec![
            StepAst {
                id: "s0".into(),
                name: None,
                primitive: StepPrimitiveAst::Save,
                kind: StepKindAst::Save {
                    fields: vec![AstMapEntry {
                        name: "value".into(),
                        value: AstValue::Reference("$vars.leaked".into()),
                        mark: None,
                    }],
                },
                mark: None,
            },
            StepAst {
                id: "s1".into(),
                name: None,
                primitive: StepPrimitiveAst::Run,
                kind: StepKindAst::Run {
                    action: vb_core::ActionId::new(1),
                    input: crate::ast::StepInputAst::Slot(SlotIdx::new(0)),
                },
                mark: None,
            },
            StepAst {
                id: "s2".into(),
                name: None,
                primitive: StepPrimitiveAst::ForEach,
                kind: StepKindAst::ForEach {
                    input: crate::ast::StepInputAst::Slot(SlotIdx::new(1)),
                    item: SlotIdx::new(3),
                    limit: 10,
                },
                mark: None,
            },
            StepAst {
                id: "s3".into(),
                name: None,
                primitive: StepPrimitiveAst::Collect,
                kind: StepKindAst::Collect {
                    source: crate::ast::StepInputAst::Slot(SlotIdx::new(2)),
                    limit: 10,
                    page_size: 5,
                },
                mark: None,
            },
            StepAst {
                id: "s4".into(),
                name: None,
                primitive: StepPrimitiveAst::Save,
                kind: StepKindAst::Save {
                    fields: vec![AstMapEntry {
                        name: "value".into(),
                        value: AstValue::I64(1),
                        mark: None,
                    }],
                },
                mark: None,
            },
            StepAst {
                id: "s5".into(),
                name: None,
                primitive: StepPrimitiveAst::Reduce,
                kind: StepKindAst::Reduce {
                    input: crate::ast::StepInputAst::Slot(SlotIdx::new(4)),
                    accumulator: SlotIdx::new(5),
                    initial: AstValue::Reference("$secrets.token".into()),
                },
                mark: None,
            },
        ],
        mark: None,
    };

    let taints = super::slot_taints_for_test(&ast).map_err(|e| format!("{e:?}"))?;
    let expected = [
        (0usize, vb_validate::type_taint::Taint::Secret),
        (1usize, vb_validate::type_taint::Taint::Secret),
        (2usize, vb_validate::type_taint::Taint::Secret),
        (3usize, vb_validate::type_taint::Taint::Secret),
        (4usize, vb_validate::type_taint::Taint::Clean),
        (5usize, vb_validate::type_taint::Taint::Secret),
    ];
    for (idx, expected_taint) in expected {
        let actual = taints.get(idx).copied().flatten();
        if actual != Some(expected_taint) {
            return Err(format!(
                "slot {idx} taint mismatch: expected Some({expected_taint:?}), got {actual:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn slot_and_step_references_enforce_type_and_propagate_taint() -> Result<(), String> {
    let ast = WorkflowAst {
        version: "velvet-ballistics/v1".into(),
        name: "ref_type_case".into(),
        trigger: TriggerAst::Manual { mark: None },
        inputs: Vec::new(),
        vars: Vec::new(),
        secrets: Vec::new(),
        result: Vec::new(),
        examples: Vec::new(),
        steps: vec![
            StepAst {
                id: "num_step".into(),
                name: None,
                primitive: StepPrimitiveAst::Save,
                kind: StepKindAst::Save {
                    fields: vec![AstMapEntry {
                        name: "value".into(),
                        value: AstValue::I64(42),
                        mark: None,
                    }],
                },
                mark: None,
            },
            StepAst {
                id: "route_slot".into(),
                name: None,
                primitive: StepPrimitiveAst::Choose,
                kind: StepKindAst::Choose {
                    condition: parsed_reference_expression("$slot.0"),
                    on_true: StepIdx::new(2),
                    on_false: StepIdx::new(2),
                },
                mark: None,
            },
            StepAst {
                id: "route_step".into(),
                name: None,
                primitive: StepPrimitiveAst::Choose,
                kind: StepKindAst::Choose {
                    condition: parsed_reference_expression("$steps.num_step"),
                    on_true: StepIdx::new(2),
                    on_false: StepIdx::new(2),
                },
                mark: None,
            },
        ],
        mark: None,
    };

    match validate_workflow_ast(&ast) {
        Err(errors) => {
            if errors.len() != 2 {
                return Err(format!("expected 2 type mismatches, got {:?}", errors.0));
            }
            for error in errors.iter() {
                ensure_choose_type_mismatch(error.clone())?;
            }
            Ok(())
        }
        Ok(()) => Err("non-boolean $slot/$steps conditions unexpectedly passed".to_owned()),
    }
}

#[test]
fn deeply_nested_parsed_expression_rejected_by_type_taint_depth_limit() -> Result<(), String> {
    let mut expr = ParsedExpression::Literal(ExpressionLiteral::Bool(true));
    for _ in 0..260usize {
        expr = ParsedExpression::Unary {
            op: crate::expression::UnaryOp::Not,
            expr: Box::new(expr),
        };
    }
    let ast = WorkflowAst {
        version: "velvet-ballistics/v1".into(),
        name: "deep_expr_case".into(),
        trigger: TriggerAst::Manual { mark: None },
        inputs: Vec::new(),
        vars: Vec::new(),
        secrets: Vec::new(),
        result: Vec::new(),
        examples: Vec::new(),
        steps: vec![StepAst {
            id: "route".into(),
            name: None,
            primitive: StepPrimitiveAst::Choose,
            kind: StepKindAst::Choose {
                condition: AstExpression::Parsed(Box::new(expr)),
                on_true: StepIdx::new(0),
                on_false: StepIdx::new(0),
            },
            mark: None,
        }],
        mark: None,
    };

    match validate_workflow_ast(&ast) {
        Err(errors)
            if matches!(
                errors.first(),
                Some(CompileError::ExpressionLimitExceeded {
                    limit: "type-check depth",
                    ..
                })
            ) =>
        {
            Ok(())
        }
        other => Err(format!(
            "expected type-check depth limit error, got {other:?}"
        )),
    }
}

#[test]
fn parse_ast_numeric_do_input_does_not_inherit_secret_slot_zero() -> Result<(), String> {
    use vb_validate::type_taint::Taint;
    let ast = parse_workflow(
        br#"version: velvet-ballistics/v1
name: numeric_input
when:
  manual: {}
secrets:
  token: TOKEN
steps:
  - id: capture
    save: {value: $secrets.token}
  - id: call
    do: {action: 1, input: 0}
  - id: done
    finish: {result: 0}
"#,
    )?;
    let taints = super::slot_taints_for_test(&ast).map_err(|e| format!("{e}"))?;
    ensure(
        taints.first() == Some(&Some(Taint::Secret)),
        "seed slot should be secret",
    )?;
    ensure(
        taints.get(1) == Some(&Some(Taint::Clean)),
        "numeric zero inherited slot taint",
    )
}
