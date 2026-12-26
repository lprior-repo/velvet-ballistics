use crate::errors::CoreError;
use crate::limits::MAX_VALUE_DEPTH;
use crate::root_bundle::errors::{ArenaNode, OwnedRootBundleError};
use crate::value::Taint;
use crate::value_store::height_over;

use super::super::arena::invariant;
use super::super::{Color, State};

pub(super) struct Frame {
    pub(super) node: ArenaNode,
    pub(super) cursor: usize,
    pub(super) max_child_height: u32,
    pub(super) taint: Taint,
}

impl Frame {
    pub(super) fn new(node: ArenaNode) -> Self {
        Self {
            node,
            cursor: 0,
            max_child_height: 0,
            taint: Taint::Clean,
        }
    }

    pub(super) fn stack(node: ArenaNode) -> Result<Vec<Frame>, OwnedRootBundleError> {
        let depth = usize::try_from(MAX_VALUE_DEPTH).map_err(|_| invariant())?;
        let mut stack = Vec::new();
        stack
            .try_reserve_exact(depth)
            .map_err(|_| OwnedRootBundleError::Checkpoint(CoreError::AllocationFailed))?;
        stack.push(Frame::new(node));
        Ok(stack)
    }

    pub(super) fn checked_height(&self) -> Result<u32, OwnedRootBundleError> {
        height_over(self.max_child_height, MAX_VALUE_DEPTH).ok_or(
            OwnedRootBundleError::GraphDepth {
                node: self.node,
                depth: self.max_child_height.saturating_add(1),
            },
        )
    }

    pub(super) fn completed_state(&self, height: u32) -> State {
        State {
            color: Color::Black,
            height,
            taint: self.taint,
        }
    }
}
