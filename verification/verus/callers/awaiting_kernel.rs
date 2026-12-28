const CALLS: [&str; 1] = ["awaiting_kernel::require_unfenced"];

#[path = "crates/vb_runtime/src/shard/types/command_queue_migration.rs"]
mod command_queue_migration {
impl ShardCommandQueue {
    pub(crate) fn require_unfenced(&self) -> RuntimeResult<()> {
        if !crate::shard::awaiting_kernel::require_unfenced(self.migration.fenced) {
            return Err(migration_invariant("migration_queue_fenced"));
        }
        Ok(())
    }
}
}
