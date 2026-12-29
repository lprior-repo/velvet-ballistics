use super::{max_slots, slot_above_max, slot_below_max, yaml_with_steps};
use crate::mod_compile_lowering::{
    SlotCompiler, canonical_finish_slot_with_step_outputs, lower_finish, lower_set,
    lower_steps_to_ir,
};
use proptest::prelude::*;
use vb_core::{
    CompiledNodeKind, ConstIdx, ConstValue, SlotIdx, StepIdx, WorkflowDigest,
    workflow::ContractResource,
};

// Explicit step references bind to allocated slots, independently of source literals.
fn resolve_seed(slot: u16) -> Result<SlotIdx, String> {
    let output = SlotIdx::new(slot);
    let result = canonical_finish_slot_with_step_outputs(
        &crate::ScalarValue::String("$step.seed".into()),
        &Default::default(),
        &[(String::from("seed"), output)].into(),
    )
    .map_err(|e| format!("cannot resolve seed slot {slot}: {e:?}"))?;
    if result != output {
        return Err(format!("expected seed slot {output:?}, got {result:?}"));
    }
    Ok(result)
}

fn explicit_finish(output: SlotIdx) -> Result<vb_core::CompiledWorkflow, crate::CompileErrors> {
    let mut builder = SlotCompiler::new();
    let terminal = StepIdx::new(1);
    let init = lower_set(StepIdx::new(0), output, ConstIdx::new(0), Some(terminal));
    let finish = lower_finish(terminal, output, &mut builder);
    lower_steps_to_ir(
        vec![init, finish],
        vec![],
        vec![],
        vec![ConstValue::I64(7)],
        builder.slot_count()?,
        0,
        "explicit",
        WorkflowDigest::from_bytes([0; 32]),
    )
}

fn literal_finish(value: i64) -> Result<(), String> {
    for token in [
        value.to_string(),
        format!("'{value}'"),
        format!("\"{value}\""),
    ] {
        let yaml = yaml_with_steps(&format!("  - id: step_a\n    finish: {{result: {token}}}"));
        let workflow =
            crate::compile_workflow(yaml.as_bytes()).map_err(|e| format!("{token}: {e:?}"))?;
        let parts = workflow.to_parts();
        if !parts.input_slots.is_empty() {
            return Err(format!("unexpected input for {token}"));
        }
        if parts.slot_count != 1 {
            return Err(format!(
                "expected one slot for {token}, got {}",
                parts.slot_count
            ));
        }
        if *parts.constants != [ConstValue::I64(value)] {
            return Err(format!(
                "wrong constants for {token}: {:?}",
                parts.constants
            ));
        }
        let [init, finish] = &*parts.nodes else {
            return Err(format!("wrong plan for {token}"));
        };
        if init
            != &lower_set(
                StepIdx::new(0),
                SlotIdx::ZERO,
                ConstIdx::new(0),
                Some(StepIdx::new(1)),
            )
        {
            return Err(format!("wrong init for {token}: {init:?}"));
        }
        if finish
            != &vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            )
        {
            return Err(format!("wrong finish for {token}: {finish:?}"));
        }
    }
    Ok(())
}

fn compile_and_expect_max_slots_error(slot: u16) -> Result<(), String> {
    literal_finish(i64::from(slot))?;
    let result = explicit_finish(resolve_seed(slot)?);
    match result {
        Err(errors) => {
            let slice = errors.as_slice();
            match slice {
                [
                    crate::CompileError::Workflow(
                        vb_core::workflow::WorkflowError::ResourceContractExceeded { resource },
                    ),
                ] => {
                    if *resource == ContractResource::Slots {
                        Ok(())
                    } else {
                        Err(format!("expected max_slots error, got: {resource}"))
                    }
                }
                other => Err(format!(
                    "expected exactly [ResourceContractExceeded max_slots], got: {other:?}"
                )),
            }
        }
        Ok(compiled) => Err(format!(
            "expected compile error, got compiled workflow with digest {:?}",
            compiled.digest()
        )),
    }
}

fn compile_and_expect_slot_index_out_of_range() -> Result<(), String> {
    literal_finish(i64::from(u16::MAX))?;
    let result = explicit_finish(resolve_seed(u16::MAX)?);
    match result {
        Err(errors) => {
            let slice = errors.as_slice();
            match slice {
                [crate::CompileError::SlotIndexOutOfRange { value }] => {
                    if *value == i64::from(u16::MAX) {
                        Ok(())
                    } else {
                        Err(format!(
                            "expected SlotIndexOutOfRange {{ value: 65535 }}, got value: {value}"
                        ))
                    }
                }
                other => Err(format!(
                    "expected exactly [SlotIndexOutOfRange {{ value: 65535 }}], got: {other:?}"
                )),
            }
        }
        Ok(compiled) => Err(format!(
            "expected compile error, got compiled workflow with digest {:?}",
            compiled.digest()
        )),
    }
}

#[test]
fn slot_at_max_minus_one_compiles() -> Result<(), String> {
    let slot = slot_below_max()?;
    literal_finish(i64::from(slot))?;
    let plan = explicit_finish(resolve_seed(slot)?).map_err(|e| format!("{e:?}"))?;
    let count = plan.to_parts().slot_count;
    if count != max_slots() {
        return Err(format!("expected {} slots, got {count}", max_slots()));
    }
    Ok(())
}
#[test]
fn finish_literal_extremes() -> Result<(), String> {
    for value in [i64::MIN, -1, 0, 65536, i64::MAX] {
        literal_finish(value)?;
    }
    Ok(())
}
#[test]
fn slot_at_max_fails_with_max_slots_error() -> Result<(), String> {
    compile_and_expect_max_slots_error(max_slots())
}
#[test]
fn slot_at_max_plus_one_fails_with_max_slots_error() -> Result<(), String> {
    compile_and_expect_max_slots_error(slot_above_max()?)
}
#[test]
fn slot_at_u16_max_fails_with_slot_index_out_of_range() -> Result<(), String> {
    compile_and_expect_slot_index_out_of_range()
}
#[test]
fn slot_5000_fails_with_max_slots_error() -> Result<(), String> {
    compile_and_expect_max_slots_error(5000)
}
proptest! {
    #[test]
    fn invalid_slot_values_rejected(slot in max_slots()..u16::MAX) {
        compile_and_expect_max_slots_error(slot).map_err(TestCaseError::fail)?;
    }
}
