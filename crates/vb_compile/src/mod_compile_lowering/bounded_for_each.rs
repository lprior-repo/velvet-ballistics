#[path = "bounded_for_each/width.rs"]
mod width;
use super::super::part_01::ForEachInputs;
use super::super::{SlotCompiler, arena_demand, list_input};
use super::{CanonicalScope, resolve_slot_reference_scoped};
use crate::{CompileError, CompileErrors};
use vb_core::{SlotIdx, StepIdx};
use vb_expr::expr_typecheck::ExprType;
use width::emitted_at_once;
#[path = "bounded_for_each/emit.rs"]
mod emit;
use emit::{emit_concurrent, emit_serial};

pub(super) struct ForEachLowering<'a> {
    pub(super) input: &'a str,
    pub(super) variable: &'a str,
    pub(super) at_once: Option<u32>,
    pub(super) body: &'a [crate::StepAst],
    pub(super) next: Option<StepIdx>,
    pub(super) scope: CanonicalScope<'a>,
    pub(super) inputs: &'a ForEachInputs,
    /// The step has an `on_error` handler. The concurrent lowering cannot route a lane to a
    /// handler outside its region, so such a loop always takes the serial lowering.
    pub(super) handled: bool,
}

fn offset(id: StepIdx, distance: usize, field: &'static str) -> Result<StepIdx, CompileErrors> {
    let distance = u16::try_from(distance)
        .map_err(|_| CompileErrors(vec![CompileError::StepIndexOutOfRange { value: distance }]))?;
    super::super::checked_step_offset(id, distance, "for_each", field)
        .map_err(|e| CompileErrors(vec![e]))
}

fn allocate(builder: &mut SlotCompiler) -> Result<SlotIdx, CompileErrors> {
    builder.allocate_slot().map_err(|e| CompileErrors(vec![e]))
}

fn resolve_input(
    index: usize,
    id: StepIdx,
    config: &ForEachLowering<'_>,
    builder: &mut SlotCompiler,
) -> Result<(SlotIdx, StepIdx, u32), CompileErrors> {
    let prelude = list_input::source_width(config.input);
    let init = offset(id, prelude, "init")?;
    let (input, ty) = if prelude == 0 && config.input.parse::<i64>().is_ok() {
        let input = builder
            .numeric_literal_slot(config.input, index, "for_each.input")
            .map_err(|e| CompileErrors(vec![e]))?;
        (
            input,
            config.scope.get_type(input).unwrap_or(ExprType::List),
        )
    } else if prelude == 0 {
        let input = resolve_slot_reference_scoped(config.input, config.scope)
            .map_err(|e| CompileErrors(vec![e]))?;
        (
            input,
            config.scope.get_type(input).unwrap_or(ExprType::Unknown),
        )
    } else {
        let input = allocate(builder)?;
        let ty = super::lower_canonical_set_expression(
            id,
            input,
            config.input,
            Some(init),
            config.scope,
            builder,
        )?;
        (input, ty)
    };
    if !matches!(ty, ExprType::List | ExprType::Unknown) {
        return Err(CompileErrors(vec![CompileError::TypeMismatch {
            field: "for_each.input",
            expected: "list",
            found: "non-list",
        }]));
    }
    builder.record_slot(input);
    let bound = list_input::input_limit(input, builder)?;
    let declared = match config.input.strip_prefix("$input.") {
        Some(name) => match config.inputs.resolve(input, name, index) {
            Ok(max) => Some(max),
            Err(CompileError::StepFieldShape { .. }) => None,
            Err(err) => return Err(CompileErrors(vec![err])),
        },
        None => None,
    };
    let limit = declared.map_or(bound, |max| max.min(bound));
    Ok((
        input,
        init,
        arena_demand::loop_items(limit, arena_demand::OPEN_FOR_EACH_ITEMS),
    ))
}

fn validate(index: usize, config: &ForEachLowering<'_>) -> Result<(), CompileErrors> {
    if config.at_once == Some(0) {
        return Err(CompileErrors(vec![CompileError::StepFieldShape {
            step: index,
            field: "for_each.at_once",
            expected: "a positive concurrency upper bound",
        }]));
    }
    crate::mod_compile_validation::validate_public_name("for_each.variable", config.variable)
        .map_err(|e| CompileErrors(vec![e]))?;
    super::validate_output_alias(config.variable).map_err(|e| CompileErrors(vec![e]))?;
    if config.variable == "step" {
        return Err(CompileErrors(vec![CompileError::InvalidName {
            field: "for_each.variable",
            value: config.variable.into(),
        }]));
    }
    if config.scope.contains_output(config.variable) || config.scope.contains_step(config.variable)
    {
        return Err(CompileErrors(vec![CompileError::DuplicateOutputName {
            name: config.variable.into(),
        }]));
    }
    super::for_each_capture::validate_for_each_capture(config.variable, config.body)?;
    Ok(())
}

fn emit_body(
    config: &ForEachLowering<'_>,
    body: StepIdx,
    capture: StepIdx,
    item: SlotIdx,
    item_type: ExprType,
    builder: &mut SlotCompiler,
) -> Result<Option<SlotIdx>, CompileErrors> {
    let mut outputs = std::collections::HashMap::new();
    let mut types = std::collections::HashMap::new();
    outputs.insert(config.variable.to_owned(), item);
    types.insert(item, item_type);
    super::super::part_14::emit_iteration_body(
        config.body,
        body,
        capture,
        CanonicalScope {
            outputs: &outputs,
            step_outputs: config.scope.step_outputs,
            slot_types: &types,
            parent: Some(&config.scope),
        },
        builder,
    )
}

pub(super) fn lower_bounded_for_each(
    index: usize,
    id: StepIdx,
    config: ForEachLowering<'_>,
    builder: &mut SlotCompiler,
) -> Result<SlotIdx, CompileErrors> {
    validate(index, &config)?;
    let (input, init, limit) = resolve_input(index, id, &config, builder)?;
    let width = super::super::part_14::iteration_body_width(config.body)
        .map_err(|e| CompileErrors(vec![e]))?;
    let concurrent = emitted_at_once(
        index,
        config.at_once,
        builder.resource_contract.max_fanout,
        config.body,
    )?;
    match concurrent.filter(|_| !config.handled) {
        Some(at_once) => emit_concurrent(&config, init, input, limit, at_once, width, builder),
        None => emit_serial(&config, init, input, limit, width, builder),
    }
}

#[cfg(test)]
mod tests {
    use crate::{CompileError, compile_workflow};

    #[test]
    fn for_each_propagates_list_max_overflow_error() -> Result<(), String> {
        let source = "\
version: velvet-ballistics/v1
name: for_each_max_overflow
when: {manual: {}}
inputs:
  items: {is: list, of: any, max: 5000000000}
steps:
  - id: loop_items
    for_each:
      input: '$input.items'
      variable: entry
      steps:
        - id: leaf
          set: {output: out, value: '$entry'}
  - id: done
    finish: {result: '$loop_items'}
";
        let Err(errors) = compile_workflow(source.as_bytes()) else {
            return Err("expected InvalidInputSchema error for list max > u32::MAX".to_owned());
        };
        check_condition!(
            errors.0.iter().any(|err| matches!(
                err,
                CompileError::InvalidInputSchema {
                    field: "inputs.max",
                    ..
                }
            )),
            "unexpected errors: {:?}",
            errors.0
        );
        Ok(())
    }
}
