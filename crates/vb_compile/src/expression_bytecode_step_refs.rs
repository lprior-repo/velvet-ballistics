#![forbid(unsafe_code)]

use super::{ExpressionReferenceResolver, split_reference_tail};
use crate::CompileError;
use vb_core::limits::{MAX_ACCESSORS, MAX_PATH_DEPTH};
use vb_core::{AccessorIdx, AccessorProgram, ExprOp, PathSegment, SlotIdx, WorkflowError};

pub(super) struct StepSlotReferenceResolver<'a> {
    pub(super) step_slots: &'a [(Box<str>, SlotIdx)],
    pub(super) accessors: &'a mut Vec<AccessorProgram>,
}

impl ExpressionReferenceResolver for StepSlotReferenceResolver<'_> {
    fn resolve_reference(&mut self, reference: &str) -> Result<ExprOp, CompileError> {
        let lowered = lower_step_reference(reference, self.step_slots, self.accessors)?;
        Ok(lowered)
    }
}

fn parse_step_reference_parts(reference: &str) -> Result<(&str, Option<&str>), CompileError> {
    let Some(body) = reference.strip_prefix('$') else {
        return Err(CompileError::UnknownReferenceRoot {
            reference: Box::<str>::from(reference),
            root: Box::<str>::from(reference),
        });
    };
    let Some((root, tail)) = body.split_once('.') else {
        return Err(CompileError::UnknownReferenceRoot {
            reference: Box::<str>::from(reference),
            root: Box::<str>::from(body),
        });
    };
    if !matches!(root, "step" | "steps") {
        return Err(CompileError::UnknownReferenceRoot {
            reference: Box::<str>::from(reference),
            root: Box::<str>::from(root),
        });
    }
    let (step_id, field) = split_reference_tail(tail);
    Ok((step_id, field))
}

fn lower_step_reference(
    reference: &str,
    step_slots: &[(Box<str>, SlotIdx)],
    accessors: &mut Vec<AccessorProgram>,
) -> Result<ExprOp, CompileError> {
    let (step_id, field) = parse_step_reference_parts(reference)?;
    let root_slot = resolve_step_slot(reference, step_id, step_slots)?;
    match field {
        Some(field_path) => {
            let path_segments = parse_field_path_segments(reference, field_path)?;
            if accessors.len() >= MAX_ACCESSORS {
                return Err(CompileError::ExpressionLoweringUnsupported {
                    feature: "accessor table overflow".into(),
                });
            }
            let index = u16::try_from(accessors.len()).map_err(|_| {
                CompileError::ExpressionLoweringUnsupported {
                    feature: "accessor table overflow".into(),
                }
            })?;
            accessors.push(AccessorProgram {
                root: root_slot,
                path: path_segments.into_boxed_slice(),
            });
            Ok(ExprOp::LoadAccessor(AccessorIdx::new(index)))
        }
        None => Ok(ExprOp::LoadSlot(root_slot)),
    }
}

fn resolve_step_slot(
    reference: &str,
    step_id: &str,
    step_slots: &[(Box<str>, SlotIdx)],
) -> Result<SlotIdx, CompileError> {
    step_slots
        .iter()
        .find(|(name, _)| name.as_ref() == step_id)
        .map(|(_, slot)| *slot)
        .ok_or_else(|| CompileError::UnknownReferenceName {
            kind: "step",
            reference: Box::<str>::from(reference),
            name: Box::<str>::from(step_id),
        })
}

fn parse_field_path_segments(
    reference: &str,
    field_path: &str,
) -> Result<Vec<PathSegment>, CompileError> {
    let mut segments = Vec::new();
    for segment in field_path.split('.') {
        if segments.len() >= MAX_PATH_DEPTH {
            return Err(CompileError::Workflow(WorkflowError::AccessorPathTooDeep {
                depth: segments.len().saturating_add(1),
                max: MAX_PATH_DEPTH,
            }));
        }
        if segment == "result" {
            segments.push(PathSegment::Index(0));
        } else {
            return Err(CompileError::UnsupportedAccessorReference {
                reference: Box::<str>::from(reference),
                root: Box::<str>::from("steps.<id>".to_string()),
                path: Box::<str>::from(field_path),
            });
        }
    }
    Ok(segments)
}
