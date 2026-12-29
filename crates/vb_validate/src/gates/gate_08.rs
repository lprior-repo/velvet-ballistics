#![forbid(unsafe_code)]

use crate::{ValidationError, ValidationResult};
use vb_core::ids::SlotIdx;
use vb_core::workflow::{AccessorProgram, PathSegment, WorkflowParts};

const MAX_ACCESSOR_PATH_DEPTH: usize = 16;

pub fn validate_gate_08_accessor_path_segments(parts: &WorkflowParts) -> ValidationResult<()> {
    validate_accessor_paths(&parts.accessors, parts.slot_count, parts.symbols_count)
}

pub(crate) enum PathError {
    Symbol { segment_index: usize, symbol: u32 },
    Invalid { segment_index: usize },
    Root { slot: usize },
    TooDeep { depth: usize, max: usize },
}
impl PathError {
    pub(crate) fn diagnostic(
        self,
        accessor_index: usize,
        slot_count: u16,
        symbols_count: u32,
    ) -> ValidationError {
        match self {
            Self::Symbol {
                segment_index,
                symbol,
            } => ValidationError::AccessorSymbolOutOfBounds {
                accessor_index,
                segment_index,
                symbol,
                symbols_count,
            },
            Self::Invalid { segment_index } => ValidationError::AccessorPathInvalid {
                accessor_index,
                segment_index,
            },
            Self::Root { slot } => ValidationError::AccessorSlotOutOfRange {
                accessor_index,
                slot,
                slot_count: usize::from(slot_count),
            },
            Self::TooDeep { depth, max } => ValidationError::AccessorPathTooDeep {
                accessor_index,
                depth,
                max,
            },
        }
    }
}

pub(super) fn validate_accessor_paths(
    accessors: &[AccessorProgram],
    slot_count: u16,
    symbols_count: u32,
) -> ValidationResult<()> {
    validate_paths(
        accessors.iter().map(|a| (a.root, a.path.as_ref())),
        slot_count,
        symbols_count,
    )
}

pub(crate) fn validate_paths<'a>(
    accessors: impl Iterator<Item = (SlotIdx, &'a [PathSegment])>,
    slot_count: u16,
    symbols_count: u32,
) -> ValidationResult<()> {
    for (index, (root, path)) in accessors.enumerate() {
        validate_path(root, path, slot_count, symbols_count)
            .map_err(|error| error.diagnostic(index, slot_count, symbols_count))?;
    }
    Ok(())
}

pub(crate) fn validate_path(
    root: SlotIdx,
    path: &[PathSegment],
    slot_count: u16,
    symbols_count: u32,
) -> Result<(), PathError> {
    if root.as_usize() >= usize::from(slot_count) {
        return Err(PathError::Root {
            slot: root.as_usize(),
        });
    }
    if path.len() > MAX_ACCESSOR_PATH_DEPTH {
        return Err(PathError::TooDeep {
            depth: path.len(),
            max: MAX_ACCESSOR_PATH_DEPTH,
        });
    }
    for (segment_index, segment) in path.iter().enumerate() {
        match segment {
            PathSegment::Field(symbol) => {
                if symbol.get() >= symbols_count {
                    return Err(PathError::Symbol {
                        segment_index,
                        symbol: symbol.get(),
                    });
                }
            }
            PathSegment::Index(index) if *index != u32::MAX => (),
            _ => return Err(PathError::Invalid { segment_index }),
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../gate_08_accessor/tests.rs"]
mod tests;
