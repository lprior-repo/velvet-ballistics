const CALLS: [&str; 3] = ["body_values::keep_last", "body_values::strip_type", "body_values::checked_sum"];

#[path = "crates/vb_compile/src/mod_compile_lowering/canonical_branch_body.rs"]
mod canonical_branch_body {
pub(in crate::mod_compile_lowering) fn emit_scoped_flat_body(
    body: &[crate::StepAst],
    start: StepIdx,
    common_next: StepIdx,
    scope: CanonicalScope<'_>,
    builder: &mut SlotCompiler,
    primitive: &'static str,
) -> Result<Option<SlotIdx>, CompileErrors> {
    body_values::strip_type(emit_scoped_typed_body(
        body,
        start,
        common_next,
        scope,
        builder,
        primitive,
    ))
}

fn emit_typed_body_inner(
    body: &[crate::StepAst],
    start: StepIdx,
    common_next: StepIdx,
    scope: CanonicalScope<'_>,
    builder: &mut SlotCompiler,
    primitive: &'static str,
    tracked: Option<SlotIdx>,
) -> Result<Option<(SlotIdx, ExprType)>, CompileErrors> {
    let mut local = BranchBindings::new(scope, primitive == "for_each");
    let mut layout =
        canonical_layout(body, start.as_usize()).map_err(|e| CompileErrors(vec![e]))?;
    if tracked.is_some() {
        let mut cursor = start.as_usize();
        for (step, entry) in body.iter().zip(&mut layout) {
            entry.start = step_idx(cursor).map_err(|e| CompileErrors(vec![e]))?;
            entry.width = body_values::checked_sum(
                entry.width,
                usize::from(super::iteration_body::produces_value(step)),
            )
            .ok_or_else(|| index_error(cursor))?;
            cursor =
                body_values::checked_sum(cursor, entry.width).ok_or_else(|| index_error(cursor))?;
        }
    }
    let mut names = vec![Box::from(""); start.as_usize()];
    names.extend(canonical_step_names(body, &layout).map_err(|e| CompileErrors(vec![e]))?);
    let mut result = None;
    let mut offset = 0usize;
    for (index, step) in body.iter().enumerate() {
        reject_body_controls(step, index)?;
        let id = body_id(start, offset, primitive)?;
        offset = body_values::checked_sum(
            offset,
            layout_width(&layout, index).map_err(|e| CompileErrors(vec![e]))?,
        )
        .ok_or_else(|| index_error(offset))?;
        let next_index = body_values::checked_sum(index, 1).ok_or_else(|| index_error(index))?;
        let next = if next_index == body.len() {
            common_next
        } else {
            body_id(start, offset, primitive)?
        };
        let control = super::part_02::canonical_controls::prepare(
            step,
            id,
            Some(next),
            &names,
            local.view(),
            builder,
        )?;
        let success = control.next.ok_or_else(|| index_error(id.as_usize()))?;
        let capture = if tracked.is_some() && super::iteration_body::produces_value(step) {
            let width =
                canonical_step_width_with_condition(step).map_err(|e| CompileErrors(vec![e]))?;
            Some(body_id(id, width, primitive)?)
        } else {
            None
        };
        let candidate = local
            .lower(
                &control.step,
                control.body,
                capture.unwrap_or(success),
                &names,
                builder,
            )?
            .map(|slot| (slot, local.type_of(slot).unwrap_or(ExprType::Unknown)));
        if let (Some(capture), Some(output)) = (capture, tracked) {
            let source = candidate
                .map(|value| value.0)
                .ok_or_else(|| index_error(capture.as_usize()))?;
            builder.push_node(vb_core::workflow::node(
                capture,
                CompiledNodeKind::Copy { source },
                Some(output),
                Some(success),
            ));
        }
        result = body_values::keep_last(result, candidate);
        super::part_02::canonical_controls::complete(&control, builder);
    }
    Ok(tracked.map(|slot| (slot, ExprType::Unknown)).or(result))
}

}
