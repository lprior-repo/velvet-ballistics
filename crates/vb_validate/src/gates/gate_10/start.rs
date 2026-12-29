#![forbid(unsafe_code)]

use super::Limits;
use crate::ValidationError;
use vb_core::workflow::CompiledNodeKind;

pub(crate) struct StartBound {
    field: &'static str,
    branch: Option<usize>,
    value: usize,
    limit: usize,
    count: &'static str,
}

impl StartBound {
    pub(super) fn diagnostic(self, node_index: usize) -> ValidationError {
        let Self {
            field,
            branch,
            value,
            limit,
            count,
        } = self;
        let what = match branch {
            Some(index) => format!("TogetherStart branch {index} step"),
            None => field.to_owned(),
        };
        ValidationError::NodeKindConstraintViolation {
            node_index,
            detail: format!("{what} {value} out of range ({count} {limit})"),
        }
    }
}

fn below(
    field: &'static str,
    value: usize,
    limit: usize,
    count: &'static str,
) -> Result<(), StartBound> {
    if value < limit {
        Ok(())
    } else {
        Err(StartBound {
            field,
            branch: None,
            value,
            limit,
            count,
        })
    }
}

// CollectStart has no Gate 10 bounds. Gate 11 validates its span.
pub(crate) fn check(kind: &CompiledNodeKind, limits: Limits) -> Result<(), StartBound> {
    match kind {
        CompiledNodeKind::ForEachStart {
            input,
            item_slot,
            body,
            done,
            ..
        } => {
            below(
                "ForEachStart input slot",
                input.as_usize(),
                limits.slots,
                "slot_count",
            )?;
            below(
                "ForEachStart item_slot",
                item_slot.as_usize(),
                limits.slots,
                "slot_count",
            )?;
            below(
                "ForEachStart body step",
                body.as_usize(),
                limits.nodes,
                "node_count",
            )?;
            below(
                "ForEachStart done step",
                done.as_usize(),
                limits.nodes,
                "node_count",
            )
        }
        CompiledNodeKind::TogetherStart { branches, join } => {
            for (index, branch) in branches.iter().enumerate() {
                below(
                    "TogetherStart branch",
                    branch.as_usize(),
                    limits.nodes,
                    "node_count",
                )
                .map_err(|error| StartBound {
                    branch: Some(index),
                    ..error
                })?;
            }
            below(
                "TogetherStart join step",
                join.as_usize(),
                limits.nodes,
                "node_count",
            )
        }
        CompiledNodeKind::ReduceStart { initial, .. } => below(
            "ReduceStart initial const index",
            initial.as_usize(),
            limits.consts,
            "const_count",
        ),
        _ => Ok(()),
    }
}
