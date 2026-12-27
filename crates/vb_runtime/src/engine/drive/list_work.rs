#![forbid(unsafe_code)]

use vb_core::value_store::ValueStore;
use vb_core::workflow::{CompiledNode, CompiledNodeKind, CompiledWorkflow, ExprOp};

/// List items that take about as long to read as an ordinary step.
const ITEMS_PER_STEP: u64 = 1_024;

/// Steps to charge for the lists that an expression reads: every list
/// operation counts as a scan of the longest list that the run holds.
pub(super) fn list_steps(plan: &CompiledWorkflow, node: &CompiledNode, store: &ValueStore) -> u64 {
    let CompiledNodeKind::EvalExpr { expr } = node.kind else {
        return 0;
    };
    let longest = store.longest_list();
    if longest < ITEMS_PER_STEP {
        return 0;
    }
    let scans = plan.expression(expr).map_or(0, |program| {
        program.ops.iter().filter(|op| reads_list(**op)).count()
    });
    let scans = u64::try_from(scans).unwrap_or(u64::MAX);
    scans.saturating_mul(longest) / ITEMS_PER_STEP
}

const fn reads_list(op: ExprOp) -> bool {
    matches!(
        op,
        ExprOp::Append | ExprOp::AppendIf | ExprOp::Contains | ExprOp::Sum | ExprOp::Unique
    )
}

#[cfg(test)]
#[path = "list_work_tests.rs"]
mod tests;
