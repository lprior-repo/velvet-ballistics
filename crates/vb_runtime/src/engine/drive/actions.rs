#![forbid(unsafe_code)]

//! Action-related drive helpers: emit slot evidence, locate the
//! collected/next/finished slot for a node, and compute the maximum
//! parallel-in-flight branch count for the workflow.

use vb_core::frame::RunFrame;
use vb_core::ids::{RunId, SlotIdx, StepIdx};
use vb_core::workflow::{CompiledNode, CompiledNodeKind, CompiledWorkflow};

use crate::engine::drive::recovery::DriveState;
use crate::engine::types::{EvidenceCollector, RuntimeEngineError, RuntimeEngineResult};
use crate::primitives::collect::{CollectFrameExtra, CollectStates};

#[path = "reduce_evidence.rs"]
mod reduce_evidence;

#[path = "loop_control_evidence.rs"]
mod loop_control_evidence;

pub(super) fn emit_error_slot_evidence(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    node: &CompiledNode,
) -> RuntimeEngineResult<()> {
    if let Some(slot) = plan.resolved_error_slot(node) {
        let value = *run.read_slot(slot).map_err(RuntimeEngineError::Core)?;
        let taint = run.read_taint(slot).map_err(RuntimeEngineError::Core)?;
        evidence
            .push_slot_written_with_taint(slot, value, taint)
            .map_err(RuntimeEngineError::Core)?;
    }
    Ok(())
}

/// Emits a `SlotWritten` evidence event for the just-finished step when
/// the node has a collect-style output slot or a plain `output` slot.
/// `read_slot` errors are recorded on the drive state (RE-004) and the
/// function returns Ok — push_* capacity errors still propagate via `?`.
pub(crate) fn emit_slot_evidence(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    collect_states: &CollectStates,
    node: &CompiledNode,
    drive_state: &mut DriveState,
) -> RuntimeEngineResult<()> {
    if skips_slot_evidence(node)
        || reduce_evidence::reduce_evidence(run, evidence, node, drive_state)?.is_some()
        || loop_control_evidence::loop_control_evidence(run, evidence, node, drive_state)?.is_some()
    {
        return Ok(());
    }
    if let Some(target) = collect_evidence_target(node) {
        emit_collect_slot_evidence(run, evidence, collect_states, target, drive_state)?;
    } else if let Some(slot) = node.output.slot() {
        emit_plain_slot_evidence(run, evidence, slot, drive_state)?;
    }
    Ok(())
}

fn skips_slot_evidence(node: &CompiledNode) -> bool {
    matches!(
        node.kind,
        CompiledNodeKind::Do { .. } | CompiledNodeKind::Ask { .. }
    )
}

fn emit_collect_slot_evidence(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    collect_states: &CollectStates,
    target: CollectEvidenceTarget,
    drive_state: &mut DriveState,
) -> RuntimeEngineResult<()> {
    let slot = target.slot();
    let value = match run.read_slot(slot) {
        Ok(value) => value,
        Err(_) => {
            drive_state.record_evidence_gap(slot);
            return Ok(());
        }
    };
    let extra = target.frame_extra(run.run_id(), collect_states);
    let taint = run.read_taint(slot).map_err(RuntimeEngineError::Core)?;
    evidence
        .push_slot_written_with_extra(slot, *value, taint, extra)
        .map_err(RuntimeEngineError::Core)
}

fn emit_plain_slot_evidence(
    run: &RunFrame,
    evidence: &mut EvidenceCollector,
    slot: SlotIdx,
    drive_state: &mut DriveState,
) -> RuntimeEngineResult<()> {
    let value = match run.read_slot(slot) {
        Ok(value) => value,
        Err(_) => {
            drive_state.record_evidence_gap(slot);
            return Ok(());
        }
    };
    let taint = run.read_taint(slot).map_err(RuntimeEngineError::Core)?;
    evidence
        .push_slot_written_with_taint(slot, *value, taint)
        .map_err(RuntimeEngineError::Core)
}

/// The slot evidence a collect node's drive step must journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CollectEvidenceTarget {
    /// Journal the collected page state captured for `slot`.
    Pagination { slot: SlotIdx },
    /// Journal the terminal collect write for `slot`, naming the
    /// `collector_slot` whose durable pagination state the finish consumed.
    Finalization {
        slot: SlotIdx,
        collector_slot: SlotIdx,
    },
}

impl CollectEvidenceTarget {
    fn slot(self) -> SlotIdx {
        match self {
            Self::Pagination { slot } | Self::Finalization { slot, .. } => slot,
        }
    }

    fn frame_extra(
        self,
        run_id: RunId,
        collect_states: &CollectStates,
    ) -> Option<CollectFrameExtra> {
        match self {
            Self::Pagination { slot } => collect_states
                .capture_state(run_id, slot)
                .map(CollectFrameExtra::Pagination),
            Self::Finalization { collector_slot, .. } => Some(CollectFrameExtra::Finalization {
                run_id,
                collector_slot,
            }),
        }
    }
}

/// The collect slot evidence this node produces, or `None` for any other
/// kind. For `CollectStart` nodes, the source slot is preferred over the
/// (possibly missing) output slot so the first page still emits a
/// collect-bearing event. The terminal `CollectFinish` write lands on the
/// node output, not the collector slot; it journals the finalization marker
/// naming the collector slot so journal replay cleans up the pagination state.
fn collect_evidence_target(node: &CompiledNode) -> Option<CollectEvidenceTarget> {
    match &node.kind {
        CompiledNodeKind::CollectStart { source, .. } => Some(CollectEvidenceTarget::Pagination {
            slot: match node.output.slot() {
                Some(output) => output,
                None => *source,
            },
        }),
        CompiledNodeKind::CollectNext { collector_slot, .. } => {
            Some(CollectEvidenceTarget::Pagination {
                slot: *collector_slot,
            })
        }
        CompiledNodeKind::CollectFinish { collector_slot, .. } => {
            Some(CollectEvidenceTarget::Finalization {
                slot: match node.output.slot() {
                    Some(output) => output,
                    None => *collector_slot,
                },
                collector_slot: *collector_slot,
            })
        }
        _ => None,
    }
}

/// Uses the constructor's shared active-branch bound. Representation overflow
/// retains the runtime BranchLimitExceeded defense for unchecked artifacts.
pub(crate) fn compute_max_parallel_in_flight(plan: &CompiledWorkflow) -> RuntimeEngineResult<u16> {
    vb_core::budget::compute_max_parallel_in_flight(
        (0..plan.node_count()).filter_map(|index| plan.node(StepIdx::new(index))),
    )
    .map_err(|error| match error {
        vb_core::WorkflowError::StepCountOverflow { actual } => {
            RuntimeEngineError::BranchLimitExceeded {
                max: usize::from(u16::MAX),
                requested: usize::try_from(actual).map_or(usize::MAX, core::convert::identity),
            }
        }
        _ => RuntimeEngineError::Core(vb_core::EngineError::InvalidCompiledWorkflow {
            reason: "invalid parallel branch budget",
        }),
    })
}
