#![forbid(unsafe_code)]

use crate::{ValidationError, ValidationResult};
use vb_core::ids::StepIdx;
use vb_core::workflow::{CompiledNodeKind, WorkflowParts};

pub(crate) fn has_prior_matching_start(
    parts: &WorkflowParts,
    index: usize,
    predicate: impl Fn(&CompiledNodeKind) -> bool,
) -> bool {
    parts
        .nodes
        .iter()
        .take(index)
        .any(|node| predicate(&node.kind))
}

pub(crate) fn step_in_loop_body(index: usize, body: StepIdx, done: StepIdx) -> bool {
    let body_index = body.as_usize();
    let done_index = done.as_usize();
    index >= body_index && index < done_index
}

pub(crate) fn require_pairing(
    matches: bool,
    index: usize,
    detail: impl Into<String>,
) -> ValidationResult<()> {
    if matches {
        return Ok(());
    }
    Err(ValidationError::NodeKindConstraintViolation {
        node_index: index,
        detail: detail.into(),
    })
}

pub(crate) fn is_matching_for_each_start(
    kind: &CompiledNodeKind,
    body: StepIdx,
    done: StepIdx,
) -> bool {
    matches!(
        kind,
        CompiledNodeKind::ForEachStart {
            body: start_body,
            done: start_done,
            ..
        } if *start_body == body && *start_done == done
    )
}

pub(crate) fn is_matching_collect_start(
    kind: &CompiledNodeKind,
    body: StepIdx,
    done: StepIdx,
) -> bool {
    matches!(
        kind,
        CompiledNodeKind::CollectStart {
            body: start_body,
            done: start_done,
            ..
        } if *start_body == body && *start_done == done
    )
}

pub(crate) fn is_matching_reduce_start(
    kind: &CompiledNodeKind,
    body: StepIdx,
    done: StepIdx,
) -> bool {
    matches!(
        kind,
        CompiledNodeKind::ReduceStart {
            body: start_body,
            done: start_done,
            ..
        } if *start_body == body && *start_done == done
    )
}

pub(crate) fn is_matching_repeat_start(
    kind: &CompiledNodeKind,
    body: StepIdx,
    done: StepIdx,
) -> bool {
    matches!(
        kind,
        CompiledNodeKind::RepeatStart {
            body: start_body,
            done: start_done,
            ..
        } if *start_body == body && *start_done == done
    )
}

pub(crate) fn is_foreach_start_done(kind: &CompiledNodeKind, index: usize) -> bool {
    matches!(
        kind,
        CompiledNodeKind::ForEachStart { done, .. } if done.as_usize() == index
    )
}

pub(crate) fn is_collect_start_done(kind: &CompiledNodeKind, index: usize) -> bool {
    matches!(
        kind,
        CompiledNodeKind::CollectStart { done, .. } if done.as_usize() == index
    )
}

pub(crate) fn is_reduce_start_done(kind: &CompiledNodeKind, index: usize) -> bool {
    matches!(
        kind,
        CompiledNodeKind::ReduceStart { done, .. } if done.as_usize() == index
    )
}

pub(crate) fn is_repeat_start_done(kind: &CompiledNodeKind, index: usize) -> bool {
    matches!(
        kind,
        CompiledNodeKind::RepeatStart { done, .. } if done.as_usize() == index
    )
}

pub(crate) fn check_step_in_range(
    step: StepIdx,
    node_count: usize,
    source_index: usize,
    label: &str,
) -> ValidationResult<()> {
    if step.as_usize() >= node_count {
        return Err(ValidationError::LoopBodyStepOutOfRange {
            step: step.as_usize(),
            node_count,
            source_node: source_index,
            label: label.to_owned(),
        });
    }
    Ok(())
}

pub(crate) fn check_next_step_in_range(
    step: StepIdx,
    node_count: usize,
    source_index: usize,
) -> ValidationResult<()> {
    if step.as_usize() >= node_count {
        return Err(ValidationError::LoopBodyStepOutOfRange {
            step: step.as_usize(),
            node_count,
            source_node: source_index,
            label: "next".to_owned(),
        });
    }
    Ok(())
}

enum SpanLabel {
    Fixed(&'static str),
    Branch(usize),
    BeforeStart(usize),
    BeforeJoin(usize),
}

pub(crate) struct SpanError {
    step: usize,
    label: SpanLabel,
}

impl SpanError {
    pub(super) fn diagnostic(self, source_node: usize, node_count: usize) -> ValidationError {
        let label = match self.label {
            SpanLabel::Fixed(text) => text.to_owned(),
            SpanLabel::Branch(i) => format!("together branch {i}"),
            SpanLabel::BeforeStart(i) => format!("together branch {i} must be after start"),
            SpanLabel::BeforeJoin(i) => format!("together join must be after branch {i}"),
        };
        ValidationError::LoopBodyStepOutOfRange {
            step: self.step,
            node_count,
            source_node,
            label,
        }
    }
}

pub(crate) fn check_start_span(
    index: usize,
    kind: &CompiledNodeKind,
    node_count: usize,
) -> Result<(), SpanError> {
    use SpanLabel::Fixed;
    let range = |step: StepIdx, label| {
        let step = step.as_usize();
        if step >= node_count {
            Err(SpanError { step, label })
        } else {
            Ok(step)
        }
    };
    let (body, done, body_label, done_label) = match kind {
        CompiledNodeKind::ForEachStart { body, done, .. } => {
            (body, done, "for_each body", "for_each done")
        }
        CompiledNodeKind::CollectStart { body, done, .. } => {
            (body, done, "collect body", "collect done")
        }
        CompiledNodeKind::RepeatStart { body, done, .. } => {
            (body, done, "repeat body", "repeat done")
        }
        CompiledNodeKind::ReduceStart { body, done, .. } => {
            (body, done, "reduce body", "reduce done")
        }
        CompiledNodeKind::TogetherStart { branches, join } => {
            for (i, branch) in branches.iter().enumerate() {
                range(*branch, SpanLabel::Branch(i))?;
            }
            let join = range(*join, Fixed("together join"))?;
            for (i, branch) in branches.iter().enumerate() {
                let step = branch.as_usize();
                if step <= index {
                    return Err(SpanError {
                        step,
                        label: SpanLabel::BeforeStart(i),
                    });
                }
                if join <= step {
                    return Err(SpanError {
                        step: join,
                        label: SpanLabel::BeforeJoin(i),
                    });
                }
            }
            return Ok(());
        }
        _ => return Ok(()),
    };
    let body = range(*body, Fixed(body_label))?;
    let done = range(*done, Fixed(done_label))?;
    if body <= index {
        return Err(SpanError {
            step: body,
            label: Fixed("loop body must be after loop start"),
        });
    }
    if done <= body {
        return Err(SpanError {
            step: done,
            label: Fixed("loop done must be after loop body"),
        });
    }
    Ok(())
}
