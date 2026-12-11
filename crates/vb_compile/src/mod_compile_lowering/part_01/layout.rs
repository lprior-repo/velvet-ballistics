//! Checked source-to-IR layout and diagnostic names.
use super::*;

pub(in crate::mod_compile_lowering) fn canonical_layout(
    steps: &[crate::StepAst],
    prefix: usize,
) -> Result<Vec<CanonicalStepLayout>, CompileError> {
    let mut layout = Vec::with_capacity(steps.len());
    let mut cursor = prefix;
    for step in steps {
        let width = canonical_step_width_with_condition(step)?;
        layout.push(CanonicalStepLayout {
            start: step_idx(cursor)?,
            width,
        });
        cursor = cursor
            .checked_add(width)
            .ok_or(CompileError::StepIndexOutOfRange { value: cursor })?;
    }
    Ok(layout)
}

pub(in crate::mod_compile_lowering) fn canonical_step_names(
    steps: &[crate::StepAst],
    layout: &[CanonicalStepLayout],
) -> Result<Vec<Box<str>>, CompileError> {
    let total = layout
        .last()
        .map(|entry| {
            entry.start.as_usize().checked_add(entry.width).ok_or(
                CompileError::StepIndexOutOfRange {
                    value: entry.start.as_usize(),
                },
            )
        })
        .transpose()?
        .unwrap_or(0);
    let mut names = Vec::with_capacity(total);
    for (index, step) in steps.iter().enumerate() {
        let width = layout_width(layout, index)?;
        for _ in 0..width {
            names.push(Box::from(step.id.as_str()));
        }
    }
    Ok(names)
}

pub(in crate::mod_compile_lowering) fn layout_start(
    layout: &[CanonicalStepLayout],
    index: usize,
) -> Result<StepIdx, CompileError> {
    layout
        .get(index)
        .map(|entry| entry.start)
        .ok_or(CompileError::StepIndexOutOfRange { value: index })
}

pub(in crate::mod_compile_lowering) fn layout_width(
    layout: &[CanonicalStepLayout],
    index: usize,
) -> Result<usize, CompileError> {
    layout
        .get(index)
        .map(|entry| entry.width)
        .ok_or(CompileError::StepIndexOutOfRange { value: index })
}

pub(in crate::mod_compile_lowering) fn named_workflow_error(
    error: CompileError,
    steps: &[crate::StepAst],
    layout: &[CanonicalStepLayout],
) -> CompileError {
    let CompileError::Workflow(vb_core::WorkflowError::BackwardEdge { from, to }) = &error else {
        return error;
    };
    CompileError::BackwardEdgeNamed {
        from: from.as_usize(),
        to: to.as_usize(),
        from_name: Box::from(step_id_at(steps, layout, from.as_usize())),
        to_name: Box::from(step_id_at(steps, layout, to.as_usize())),
    }
}

fn step_id_at<'a>(
    steps: &'a [crate::StepAst],
    layout: &[CanonicalStepLayout],
    index: usize,
) -> &'a str {
    let mut cursor = 0_usize;
    for (position, step) in steps.iter().enumerate() {
        let (start, width) = layout
            .get(position)
            .map_or((cursor, 1), |entry| (entry.start.as_usize(), entry.width));
        let end = start.saturating_add(width);
        if index >= start && index < end {
            return step.id.as_str();
        }
        cursor = end;
    }
    "?"
}

pub(in crate::mod_compile_lowering) fn next_layout_start(
    layout: &[CanonicalStepLayout],
    index: usize,
) -> Result<Option<StepIdx>, CompileError> {
    let next = index
        .checked_add(1)
        .ok_or(CompileError::StepIndexOutOfRange { value: index })?;
    Ok(layout.get(next).map(|entry| entry.start))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_step(id: &str) -> crate::StepAst {
        crate::StepAst {
            id: id.to_owned(),
            name: None,
            condition: None,
            primitive: crate::StepPrimitive::Set {
                output: id.to_owned(),
                value: "1".to_owned(),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }
    }

    #[test]
    fn named_workflow_error_respects_prelude_prefix_offset() -> Result<(), CompileError> {
        let steps = [set_step("first"), set_step("second")];
        let layout = canonical_layout(&steps, 2)?;
        let error = named_workflow_error(
            CompileError::Workflow(vb_core::WorkflowError::BackwardEdge {
                from: StepIdx::new(3),
                to: StepIdx::new(2),
            }),
            &steps,
            &layout,
        );
        assert!(matches!(
            error,
            CompileError::BackwardEdgeNamed {
                from: 3,
                to: 2,
                ref from_name,
                ref to_name,
            } if from_name.as_ref() == "second" && to_name.as_ref() == "first"
        ));

        let prelude_edge = named_workflow_error(
            CompileError::Workflow(vb_core::WorkflowError::BackwardEdge {
                from: StepIdx::new(2),
                to: StepIdx::new(0),
            }),
            &steps,
            &layout,
        );
        assert!(matches!(
            prelude_edge,
            CompileError::BackwardEdgeNamed {
                from: 2,
                to: 0,
                ref from_name,
                ref to_name,
            } if from_name.as_ref() == "first" && to_name.as_ref() == "?"
        ));
        Ok(())
    }
}
