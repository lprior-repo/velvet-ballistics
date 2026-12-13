
impl Shard {
    pub(crate) fn restore_recovered_gates(
        &mut self,
        run: RunId,
        open_gates: &[crate::shard::types::OpenGate],
        bound_open_gates: &[crate::shard::types::BoundOpenGate],
        boundary_kind: crate::recovery::RecoveredRunBoundaryKind,
    ) -> RuntimeResult<bool> {
        if open_gates.is_empty() && bound_open_gates.is_empty() {
            return Ok(false);
        }
        if boundary_kind != crate::recovery::RecoveredRunBoundaryKind::None {
            return Err(RuntimeError::Recovery {
                error: "recovered run has both an open gate and a suspended boundary".to_string(),
            });
        }
        if !open_gates.is_empty() && !bound_open_gates.is_empty() {
            return Err(RuntimeError::Recovery {
                error: "recovered run has both legacy and bound open gates".to_string(),
            });
        }
        if open_gates.is_empty() {
            self.restore_bound_open_gates(run, bound_open_gates)?;
        } else {
            self.restore_open_gates(run, open_gates)?;
        }
        self.apply(run, crate::shard::types::RuntimeEvent::AwaitAction)?;
        Ok(true)
    }
}
