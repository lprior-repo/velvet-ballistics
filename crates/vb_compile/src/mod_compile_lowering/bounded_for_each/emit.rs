use super::super::super::{SlotCompiler, list_input};
use super::{ForEachLowering, allocate, emit_body, offset};
use crate::{CompileError, CompileErrors};
use vb_core::{
    BranchCount, CompiledNodeKind as K, ExprOp, ExprProgram, SlotIdx, StepIdx, WorkflowError,
    workflow::node,
};

pub(super) fn emit_concurrent(
    config: &ForEachLowering<'_>,
    init: StepIdx,
    input: SlotIdx,
    limit: u32,
    at_once: u16,
    width: usize,
    builder: &mut SlotCompiler,
) -> Result<SlotIdx, CompileErrors> {
    let body = offset(init, 1, "body")?;
    let lane_end = offset(body, width, "lane end")?;
    let join = offset(lane_end, 1, "join")?;
    let item = allocate(builder)?;
    let result = allocate(builder)?;
    let item_type = list_input::item_type(input, builder, config.scope);
    builder.push_node(node(
        init,
        K::ForEachConcurrentStart {
            input,
            item_slot: item,
            limit: limit.into(),
            at_once: BranchCount::new(at_once),
            body,
            join,
        },
        None,
        None,
    ));
    let output = emit_body(config, body, lane_end, item, item_type, builder)?;
    builder.push_node(node(
        lane_end,
        K::ConcurrentLaneEnd {
            owner: init,
            result: output,
        },
        None,
        Some(join),
    ));
    builder.push_node(node(
        join,
        K::ConcurrentGroupJoin { owner: init },
        Some(result),
        config.next,
    ));
    Ok(result)
}

pub(super) fn emit_serial(
    config: &ForEachLowering<'_>,
    init: StepIdx,
    input: SlotIdx,
    limit: u32,
    width: usize,
    builder: &mut SlotCompiler,
) -> Result<SlotIdx, CompileErrors> {
    let taint = offset(init, 1, "source taint")?;
    let start = offset(init, 2, "start")?;
    let body = offset(init, 3, "body")?;
    let append = offset(body, width, "append")?;
    let advance = offset(append, 1, "next")?;
    let join = offset(advance, 1, "join")?;
    let item_type = list_input::item_type(input, builder, config.scope);
    let accumulator = allocate(builder)?;
    let iterator = allocate(builder)?;
    let item = allocate(builder)?;
    let result = allocate(builder)?;
    builder.push_node(node(
        init,
        K::BuildList {
            items: Box::new([]),
        },
        Some(accumulator),
        Some(taint),
    ));
    let condition = builder.push_constant(vb_core::ConstValue::Bool(false))?;
    let expr = ExprProgram::try_from_ops(Box::from([
        ExprOp::LoadSlot(accumulator),
        ExprOp::LoadSlot(input),
        ExprOp::LoadConst(condition),
        ExprOp::AppendIf,
    ]))
    .map_err(|e| CompileErrors(vec![CompileError::Workflow(WorkflowError::Expression(e))]))?;
    let expr = builder.push_expression(expr)?;
    builder.push_node(node(
        taint,
        K::EvalExpr { expr },
        Some(accumulator),
        Some(start),
    ));
    builder.push_node(node(
        start,
        K::ForEachStart {
            input,
            item_slot: item,
            limit: limit.into(),
            body,
            done: join,
        },
        Some(iterator),
        None,
    ));
    let output = emit_body(config, body, append, item, item_type, builder)?;
    let value = match output {
        Some(slot) => ExprOp::LoadSlot(slot),
        None => ExprOp::LoadConst(builder.push_constant(vb_core::ConstValue::Null)?),
    };
    let expr = ExprProgram::try_from_ops(Box::from([
        ExprOp::LoadSlot(accumulator),
        value,
        ExprOp::Append,
    ]))
    .map_err(|e| CompileErrors(vec![CompileError::Workflow(WorkflowError::Expression(e))]))?;
    let expr = builder
        .push_expression(expr)
        .map_err(|e| CompileErrors(vec![e]))?;
    builder.push_node(node(
        append,
        K::EvalExpr { expr },
        Some(accumulator),
        Some(advance),
    ));
    builder.push_node(node(
        advance,
        K::ForEachNext {
            iterator_slot: iterator,
            body,
            done: join,
        },
        Some(item),
        None,
    ));
    builder.push_node(node(
        join,
        K::ForEachJoin {
            output: accumulator,
        },
        Some(result),
        config.next,
    ));
    Ok(result)
}
