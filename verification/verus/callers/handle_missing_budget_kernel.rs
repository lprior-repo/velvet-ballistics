const CALLS: [&str; 1] = ["handle_missing_budget_kernel::handle_missing_budget"];

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/resource_ledger.rs"]
mod resource_ledger {
impl crate::shard::Shard {
    fn handle_missing_budget(&self) -> RuntimeResult<()> {
        if !crate::shard::handle_missing_budget_kernel::handle_missing_budget(
            self.ledger.aggregate_capacity.is_some(),
        ) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "aggregate_budget_required",
            });
        }
        Ok(())
    }
}
}
