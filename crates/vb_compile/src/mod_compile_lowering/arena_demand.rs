#![forbid(unsafe_code)]

//! How much of a run's value store the loops of a plan use when every list has
//! its longest declared length. Values are never removed from a store, and each
//! loop item stores a new cursor and a copy of the results so far.

use crate::{CompileError, CompileErrors};
use vb_core::limits::{MAX_LIST_ITEMS_PER_VALUE, MAX_VALUE_EDGES, MAX_VALUE_STORE_BYTES};
use vb_core::value_store::{list_bytes, object_bytes};
use vb_core::{
    CompiledInputSlot, CompiledNodeKind as K, ExprOp, ExprProgram, InputSlotKind, WorkflowParts,
};

/// Items that a `for_each` takes from a list without a declared maximum.
pub(super) const OPEN_FOR_EACH_ITEMS: u32 = 500;
/// Items that a `reduce` takes from a list without a declared maximum.
pub(super) const OPEN_REDUCE_ITEMS: u32 = 1_000;

/// The loop bound for a list limit, where the largest limit means none was declared.
pub(super) fn loop_items(limit: u32, open: u32) -> u32 {
    if usize::try_from(limit) == Ok(MAX_LIST_ITEMS_PER_VALUE) {
        open
    } else {
        limit
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Demand {
    entries: u64,
    edges: u64,
    bytes: u64,
}

impl Demand {
    fn list(items: u64) -> Self {
        Self {
            entries: 1,
            edges: items,
            bytes: list_bytes(usize::try_from(items).unwrap_or(usize::MAX)),
        }
    }

    fn object(fields: usize) -> Self {
        Self {
            entries: 1,
            edges: u64::try_from(fields).unwrap_or(u64::MAX).saturating_mul(2),
            bytes: object_bytes(fields),
        }
    }

    fn times(self, count: u64) -> Self {
        Self {
            entries: self.entries.saturating_mul(count),
            edges: self.edges.saturating_mul(count),
            bytes: self.bytes.saturating_mul(count),
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            entries: self.entries.saturating_add(other.entries),
            edges: self.edges.saturating_add(other.edges),
            bytes: self.bytes.saturating_add(other.bytes),
        }
    }

    /// The result lists of a loop: one of every length up to `items`.
    fn results(items: u64) -> Self {
        let edges = items.saturating_mul(items.saturating_add(1)) / 2;
        let payload = Self::list(edges);
        let empty = Self::list(0);
        Self {
            entries: items,
            edges,
            bytes: payload
                .bytes
                .saturating_sub(empty.bytes)
                .saturating_add(empty.bytes.saturating_mul(items)),
        }
    }
}

/// Give the plan an arena that its loops can finish in, or refuse it.
pub(super) fn fit(parts: &mut WorkflowParts) -> Result<(), CompileErrors> {
    let has_loop = parts.nodes.iter().any(|node| region(&node.kind).is_some());
    if !has_loop {
        return Ok(());
    }
    let demand = demand(parts);
    let slots = u16::try_from(demand.entries).ok();
    let fits = demand.edges <= MAX_VALUE_EDGES && demand.bytes <= MAX_VALUE_STORE_BYTES;
    match slots {
        Some(slots) if fits => {
            let contract = &mut parts.resource_contract;
            contract.max_slots = contract.max_slots.max(slots);
            Ok(())
        }
        _ => Err(CompileError::InvalidInputSchema {
            field: "inputs.max",
            expected: "list maximums that every loop over them can finish: one run holds at most 65535 values, 1000000 list items and object references, and 24 MiB, and a for_each stores its results again for every item",
        }
        .into()),
    }
}

fn demand(parts: &WorkflowParts) -> Demand {
    let mut open: Vec<(usize, u64)> = Vec::new();
    let mut total = parts
        .input_slots
        .iter()
        .map(input)
        .fold(Demand::default(), Demand::plus);
    total.entries = total.entries.saturating_add(u64::from(parts.symbols_count));
    for (index, node) in parts.nodes.iter().enumerate() {
        open.retain(|(end, _)| *end > index);
        let runs = open
            .iter()
            .fold(1, |runs: u64, (_, items)| runs.saturating_mul(*items));
        total = total.plus(step(&node.kind, &parts.expressions).times(runs));
        if let Some((end, items)) = region(&node.kind) {
            open.push((end, items));
        }
    }
    total
}

fn input(slot: &CompiledInputSlot) -> Demand {
    if slot.kind != InputSlotKind::List {
        return Demand::default();
    }
    let max = slot.constraint.max.and_then(|max| u32::try_from(max).ok());
    let items = u64::from(loop_items(
        max.unwrap_or(u32::from(u16::MAX)),
        OPEN_FOR_EACH_ITEMS,
    ));
    let list = Demand::list(items);
    match slot.constraint.element {
        Some(InputSlotKind::I64 | InputSlotKind::F64 | InputSlotKind::Bool) => list,
        _ => list.plus(Demand::list(0).times(items)),
    }
}

/// Where a loop ends and how often its body runs at most.
fn region(kind: &K) -> Option<(usize, u64)> {
    let (end, items) = match kind {
        K::ForEachStart { limit, done, .. } => (done, limit.get()),
        K::ForEachConcurrentStart { limit, join, .. } => (join, limit.get()),
        K::ReduceStart { limit, done, .. } => (done, *limit),
        K::RepeatStart {
            max_attempts, done, ..
        } => (done, u32::from(max_attempts.get())),
        K::CollectStart {
            limit,
            page_size,
            done,
            ..
        } => (done, limit.get().div_ceil((*page_size).max(1))),
        _ => return None,
    };
    Some((end.as_usize(), u64::from(items)))
}

/// The values that one execution of a step stores.
fn step(kind: &K, expressions: &[ExprProgram]) -> Demand {
    match kind {
        K::BuildList { items } => Demand::list(u64::try_from(items.len()).unwrap_or(u64::MAX)),
        K::BuildObject { fields } => Demand::object(fields.len()),
        K::EvalExpr { expr } => {
            let ops = expressions
                .get(expr.as_usize())
                .map_or(&[][..], |program| &program.ops);
            let copies = ops.iter().filter(|op| {
                matches!(
                    op,
                    ExprOp::Append | ExprOp::AppendIf | ExprOp::Merge | ExprOp::Unique
                )
            });
            Demand::list(0).times(u64::try_from(copies.count()).unwrap_or(u64::MAX))
        }
        // The appends of a serial loop are counted as steps, so count its lists as items only.
        K::ForEachStart { limit, .. } => {
            let results = Demand::results(u64::from(limit.get()));
            let empty = Demand::list(0).times(results.entries);
            Demand::list(2).plus(Demand {
                entries: 0,
                edges: results.edges,
                bytes: results.bytes.saturating_sub(empty.bytes),
            })
        }
        K::ForEachConcurrentStart { limit, .. } => {
            Demand::list(0).plus(Demand::results(u64::from(limit.get())))
        }
        K::ForEachNext { .. } | K::ReduceStart { .. } | K::ReduceNext { .. } => Demand::list(2),
        K::CollectStart { page_size, .. } => Demand::list(u64::from(*page_size)),
        K::TogetherStart { branches, .. } => {
            Demand::list(u64::try_from(branches.len()).unwrap_or(u64::MAX))
        }
        K::CollectPage { .. } | K::CollectNext { .. } | K::TogetherBranch { .. } => Demand::list(1),
        _ => Demand::default(),
    }
}

#[cfg(test)]
#[path = "arena_demand_tests.rs"]
mod tests;
