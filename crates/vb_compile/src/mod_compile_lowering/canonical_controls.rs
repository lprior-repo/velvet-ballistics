use super::*;
use vb_core::{
    CompiledNodeKind, ExprBranch,
    workflow::{ErrorRouting, node},
};
use vb_expr::expr_typecheck::ExprType;

pub(in crate::mod_compile_lowering) struct PreparedControl {
    pub step: crate::StepAst,
    with_input: Option<SlotIdx>,
    pub body: StepIdx,
    pub next: Option<StepIdx>,
    pub handler: Option<StepIdx>,
    pub first_node: usize,
    pub retry: Option<vb_core::workflow::CompiledRetryPolicy>,
}

impl PreparedControl {
    pub(in crate::mod_compile_lowering) fn action_operands(
        &self,
        index: usize,
        action: &str,
        text: &str,
        scope: CanonicalScope<'_>,
        builder: &SlotCompiler,
    ) -> Result<(vb_core::ActionId, SlotIdx), CompileErrors> {
        let action = super::canonical_do::resolve_action_id(action, index)?;
        // `with` has already emitted a value. Its slot is never source text.
        let input = if let Some(slot) = self.with_input {
            slot
        } else if text.parse::<i64>().is_ok() {
            builder
                .numeric_literal_slot(text, index, "do.input")
                .map_err(|e| CompileErrors(vec![e]))?
        } else {
            resolve_slot_reference_scoped(text, scope).map_err(|e| CompileErrors(vec![e]))?
        };
        Ok((action, input))
    }
}

/// A guarded step on the last top-level step has no following step, so a false guard would end
/// the run with MissingNextStep. Refuse it at compile time.
fn require_next_for_guard(next: Option<StepIdx>, id: StepIdx) -> Result<(), CompileErrors> {
    if next.is_some() {
        return Ok(());
    }
    Err(CompileErrors(vec![CompileError::StepFieldShape {
        step: id.as_usize(),
        field: "if",
        expected: "a following step for the case where the condition is false",
    }]))
}

pub(in crate::mod_compile_lowering) fn prepare(
    step: &crate::StepAst,
    id: StepIdx,
    next: Option<StepIdx>,
    names: &[Box<str>],
    scope: CanonicalScope<'_>,
    builder: &mut SlotCompiler,
) -> Result<PreparedControl, CompileErrors> {
    let first_node = builder.nodes.len();
    let retry = retry_policy(step, id)?;
    let success = step
        .then
        .as_deref()
        .map(|label| target(label, id, names))
        .transpose()?
        .or(next);
    let handler = step
        .on_error
        .as_ref()
        .map(|error| target(&error.handler, id, names))
        .transpose()?;
    let body = if let Some(condition) = &step.condition {
        require_next_for_guard(next, id)?;
        let (condition, inferred) = compile_canonical_expression(condition, scope, builder)?;
        if inferred != ExprType::Bool {
            return Err(CompileErrors(vec![CompileError::TypeMismatch {
                field: "if",
                expected: "boolean",
                found: "non-boolean",
            }]));
        }
        let body = checked_step_offset(id, 1, "if", "body").map_err(|e| CompileErrors(vec![e]))?;
        builder.push_node(node(
            id,
            CompiledNodeKind::Choose {
                branches: Box::from([ExprBranch {
                    condition,
                    target: body,
                }]),
                otherwise: next.into(),
            },
            None,
            None,
        ));
        body
    } else {
        id
    };
    let mut plain = step.clone();
    let (body, with_input) = if let Some(value) = &step.with {
        if !matches!(plain.primitive, crate::StepPrimitive::Do { .. }) {
            return Err(CompileErrors(vec![CompileError::StepFieldShape {
                step: id.as_usize(),
                field: "with",
                expected: "an action step",
            }]));
        }
        let (input, _) = super::canonical_values::emit(value, true, scope, builder)?;
        let body = step_idx(builder.nodes.len()).map_err(|e| CompileErrors(vec![e]))?;
        (body, Some(input))
    } else {
        (body, None)
    };
    plain.with = None;
    plain.condition = None;
    plain.then = None;
    plain.on_error = None;
    plain.retry = None;
    Ok(PreparedControl {
        step: plain,
        with_input,
        body,
        next: success,
        handler,
        first_node,
        retry,
    })
}

pub(in crate::mod_compile_lowering) fn complete(
    control: &PreparedControl,
    builder: &mut SlotCompiler,
) {
    for node in builder.nodes.iter_mut().skip(control.first_node) {
        if node.id == control.body && matches!(node.kind, CompiledNodeKind::Do { .. }) {
            node.retry = control.retry;
            if let Some(policy) = control.retry {
                builder.resource_contract.max_retry_attempts = builder
                    .resource_contract
                    .max_retry_attempts
                    .max(policy.max_attempts);
            }
        }
    }
    for node in builder.nodes.iter().skip(control.first_node) {
        builder.display_names.entry(node.id).or_insert_with(|| {
            control
                .step
                .name
                .as_deref()
                .unwrap_or(&control.step.id)
                .into()
        });
    }
    if let Some(handler) = control.handler {
        for node in builder.nodes.iter_mut().skip(control.first_node) {
            if matches!(node.routing.error, ErrorRouting::None) {
                node.routing.error = ErrorRouting::Handler {
                    handler,
                    error_slot: None,
                };
            }
        }
    }
}

fn retry_policy(
    step: &crate::StepAst,
    id: StepIdx,
) -> Result<Option<vb_core::workflow::CompiledRetryPolicy>, CompileErrors> {
    let Some(retry) = &step.retry else {
        return Ok(None);
    };
    let invalid = || {
        CompileErrors(vec![CompileError::StepFieldShape {
            step: id.as_usize(),
            field: "try_again",
            expected: "an action with 1..=3 total attempts and a bounded constant delay (ms, s, m, h, d)",
        }])
    };
    if !matches!(step.primitive, crate::StepPrimitive::Do { .. })
        || retry.max_attempts == 0
        || retry.max_attempts > vb_core::ResourceContract::DEFAULT.max_retry_attempts
    {
        return Err(invalid());
    }
    let delay_ms = retry
        .delay
        .as_deref()
        .map(delay_millis)
        .transpose()
        .map_err(|()| invalid())?
        .unwrap_or(0);
    Ok(Some(vb_core::workflow::CompiledRetryPolicy {
        max_attempts: retry.max_attempts,
        delay_ms,
    }))
}

fn delay_millis(text: &str) -> Result<u64, ()> {
    let text = text.trim();
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let amount = text.get(..end).ok_or(())?.parse::<u64>().map_err(|_| ())?;
    let unit = match text.get(end..).ok_or(())?.trim() {
        "" | "ms" => 1,
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        _ => return Err(()),
    };
    amount
        .checked_mul(unit)
        .filter(|value| *value <= vb_core::workflow::CompiledRetryPolicy::MAX_DELAY_MS)
        .ok_or(())
}

fn target(label: &str, id: StepIdx, names: &[Box<str>]) -> Result<StepIdx, CompileErrors> {
    let index = names
        .iter()
        .position(|name| name.as_ref() == label)
        .ok_or_else(|| {
            CompileErrors(vec![CompileError::UnknownStepLabel {
                step: id.as_usize(),
                label: label.into(),
            }])
        })?;
    let target = u16::try_from(index)
        .map(StepIdx::new)
        .map_err(|_| CompileErrors(vec![CompileError::StepIndexOutOfRange { value: index }]))?;
    if target <= id {
        return Err(CompileErrors(vec![CompileError::StepFieldShape {
            step: id.as_usize(),
            field: "control target",
            expected: "a later step in the same lexical body",
        }]));
    }
    Ok(target)
}
