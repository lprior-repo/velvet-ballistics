#![forbid(unsafe_code)]

use indexmap::IndexMap;
use vb_core::InputSlotKind;
use vb_core::ids::RunId;
use vb_core::limits::{MAX_SYMBOL_BYTES_PER_VALUE, MAX_VALUE_STORE_BYTES};
use vb_core::value_store::{list_bytes, object_bytes, text_bytes, within};
use vb_core::workflow::{CompiledNodeKind as K, CompiledWorkflow, ExprOp};

use crate::{RuntimeError, RuntimeResult};

/// Memory that the values of all active runs of one shard may hold.
pub const DEFAULT_SHARD_VALUE_BYTES: u64 = 4_294_967_296;

const RESOURCE: &str = "value_store_bytes";

/// Value bytes reserved by the active runs of a shard. Every run is charged
/// the most it can ever hold, so its growth never needs a second decision.
#[derive(Debug)]
pub(crate) struct ValueReservations {
    limit: u64,
    reserved: u64,
    runs: IndexMap<RunId, u64>,
}

impl Default for ValueReservations {
    fn default() -> Self {
        Self {
            limit: DEFAULT_SHARD_VALUE_BYTES,
            reserved: 0,
            runs: IndexMap::new(),
        }
    }
}

impl ValueReservations {
    /// The total with one more run, or the refusal of that run.
    pub(crate) fn admit(&self, run: RunId, bytes: u64) -> RuntimeResult<u64> {
        if self.runs.contains_key(&run) {
            return Err(RuntimeError::RunAlreadyExists);
        }
        within(self.reserved, bytes, self.limit).ok_or(RuntimeError::ResourceQuotaExceeded {
            resource: RESOURCE,
            requested: self.reserved.saturating_add(bytes),
            available: self.limit,
        })
    }

    pub(crate) fn reserve_slot(&mut self) -> RuntimeResult<()> {
        self.runs
            .try_reserve(1)
            .map_err(|_| vb_core::CoreError::AllocationFailed.into())
    }

    /// Charge an admitted run. `total` comes from `admit`.
    pub(crate) fn charge(&mut self, run: RunId, bytes: u64, total: u64) {
        self.runs.insert(run, bytes);
        self.reserved = total;
    }

    pub(crate) fn release(&mut self, run: RunId) -> RuntimeResult<()> {
        let Some(bytes) = self.runs.get(&run) else {
            return Ok(());
        };
        self.reserved = self
            .reserved
            .checked_sub(*bytes)
            .ok_or(RuntimeError::ResourceAccountingUnderflow { resource: RESOURCE })?;
        self.runs.swap_remove(&run);
        Ok(())
    }

    pub(crate) fn release_all(&mut self) {
        self.runs.clear();
        self.reserved = 0;
    }
}

impl crate::shard::Shard {
    /// Set the memory that the values of all active runs may hold together.
    pub fn set_value_bytes_limit(&mut self, limit: u64) -> RuntimeResult<()> {
        let ledger = &mut self.ledger.values;
        if ledger.reserved > limit {
            return Err(RuntimeError::ResourceQuotaExceeded {
                resource: RESOURCE,
                requested: ledger.reserved,
                available: limit,
            });
        }
        ledger.limit = limit;
        Ok(())
    }

    /// (bytes reserved by active runs, limit of this shard)
    #[must_use]
    pub const fn value_bytes_reserved(&self) -> (u64, u64) {
        (self.ledger.values.reserved, self.ledger.values.limit)
    }
}

/// The most value bytes that a run of `workflow` may hold. It depends on the
/// workflow alone, so a restart charges a run what its admission charged.
pub(crate) fn reserved_bytes(workflow: &CompiledWorkflow) -> u64 {
    planned_bytes(workflow).map_or(MAX_VALUE_STORE_BYTES, |bytes| {
        bytes.min(MAX_VALUE_STORE_BYTES)
    })
}

// Nothing for a plan that repeats a step or copies a value of unknown size.
// Every other step runs at most once: edges outside loops only go forward.
fn planned_bytes(workflow: &CompiledWorkflow) -> Option<u64> {
    let texts = workflow.source_metadata().map_or(0, |metadata| {
        metadata
            .symbols()
            .iter()
            .map(|text| text_bytes(text.len()))
            .fold(0, u64::saturating_add)
    });
    let inputs = workflow
        .input_slots()
        .iter()
        .try_fold(texts, |total, input| {
            Some(total.saturating_add(input_bytes(input.kind)?))
        })?;
    (0..workflow.node_count()).try_fold(inputs, |total, step| {
        let kind = &workflow.node(vb_core::StepIdx::new(step))?.kind;
        Some(total.saturating_add(node_bytes(workflow, kind)?))
    })
}

fn input_bytes(kind: InputSlotKind) -> Option<u64> {
    match kind {
        InputSlotKind::Null | InputSlotKind::Bool | InputSlotKind::I64 | InputSlotKind::F64 => {
            Some(0)
        }
        InputSlotKind::Symbol => Some(text_bytes(MAX_SYMBOL_BYTES_PER_VALUE)),
        _ => None,
    }
}

fn node_bytes(workflow: &CompiledWorkflow, kind: &K) -> Option<u64> {
    match kind {
        K::Nop
        | K::SetConst { .. }
        | K::Copy { .. }
        | K::Do { .. }
        | K::Choose { .. }
        | K::ChooseSlot { .. }
        | K::WaitUntil { .. }
        | K::WaitEvent { .. }
        | K::Ask { .. }
        | K::AskResume { .. }
        | K::Jump { .. }
        | K::Finish { .. } => Some(0),
        K::BuildObject { fields } => Some(object_bytes(fields.len())),
        K::BuildList { items } => Some(list_bytes(items.len())),
        K::EvalExpr { expr } => {
            let copies = workflow.expression(*expr)?.ops.iter().any(|op| {
                matches!(
                    op,
                    ExprOp::Append | ExprOp::AppendIf | ExprOp::Merge | ExprOp::Unique
                )
            });
            (!copies).then_some(0)
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "value_reservation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "value_pool_replay.rs"]
mod pool_replay;
