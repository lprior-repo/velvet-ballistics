#[derive(Default)]
pub struct IntrospectionRegistry {
    inner: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<RunId, u64>>>,
    next_epoch: u64,
}

impl IntrospectionRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock_or_recover(
        inner: &std::sync::Arc<std::sync::Mutex<std::collections::HashMap<RunId, u64>>>,
    ) -> std::sync::MutexGuard<'_, std::collections::HashMap<RunId, u64>> {
        match inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn inspect_handle(&self, run: RunId, epoch: u64) -> InspectHandle {
        InspectHandle {
            run,
            epoch,
            registry: self.inner.clone(),
        }
    }

    pub fn register(&mut self, run: RunId) -> RuntimeResult<InspectHandle> {
        let mut guard = Self::lock_or_recover(&self.inner);

        if guard.contains_key(&run) {
            return Err(crate::RuntimeError::RunAlreadyExists);
        }

        let epoch = self.next_epoch;
        self.next_epoch = self
            .next_epoch
            .checked_add(1)
            .ok_or(crate::RuntimeError::IntrospectionEpochExhausted)?;
        guard.insert(run, epoch);

        Ok(self.inspect_handle(run, epoch))
    }

    pub fn register_with_overlap_policy(
        &mut self,
        run: RunId,
    ) -> RuntimeResult<(InspectHandle, Result<(), RegisterOverlapOutcome>)> {
        let mut guard = Self::lock_or_recover(&self.inner);

        let (outcome, epoch) = if let Some(&old_epoch) = guard.get(&run) {
            let new_epoch = advance_registration_epoch(&mut self.next_epoch)?;
            guard.insert(run, new_epoch);
            (
                Err(RegisterOverlapOutcome::Replaced {
                    old_epoch,
                    new_epoch,
                }),
                new_epoch,
            )
        } else {
            let epoch = advance_registration_epoch(&mut self.next_epoch)?;
            guard.insert(run, epoch);
            (Ok(()), epoch)
        };
        Ok((self.inspect_handle(run, epoch), outcome))
    }

    pub fn unregister(&mut self, run: RunId) -> RuntimeResult<UnregisterOutcome> {
        let mut guard = Self::lock_or_recover(&self.inner);

        if guard.remove(&run).is_some() {
            Ok(UnregisterOutcome::Unregistered)
        } else {
            Ok(UnregisterOutcome::Missing)
        }
    }

    pub fn unregister_all(&mut self) -> RuntimeResult<usize> {
        let mut guard = Self::lock_or_recover(&self.inner);
        let count = guard.len();
        guard.clear();
        Ok(count)
    }

    #[must_use]
    pub fn is_visible(&self, run: RunId) -> bool {
        match self.inner.lock() {
            Ok(guard) => guard.contains_key(&run),
            Err(poisoned) => poisoned.into_inner().contains_key(&run),
        }
    }
}

#[cfg(test)]
impl IntrospectionRegistry {
    pub(crate) fn inner_arc_for_test(
        &self,
    ) -> std::sync::Arc<std::sync::Mutex<std::collections::HashMap<RunId, u64>>> {
        self.inner.clone()
    }
}
fn advance_registration_epoch(next_epoch: &mut u64) -> crate::RuntimeResult<u64> {
    let current = *next_epoch;
    *next_epoch = current
        .checked_add(1)
        .ok_or(crate::RuntimeError::IntrospectionEpochExhausted)?;
    Ok(current)
}

pub struct InspectSnapshotFormatter;

impl InspectSnapshotFormatter {
    #[must_use]
    #[cold]
    pub fn format_snapshot(response: &InspectResponse) -> String {
        match response {
            InspectResponse::Found(snap) => {
                format!(
                    "InspectSnapshot {{ run: {:?}, correlation: {}, pc: {:?}, executed: {} }}",
                    snap.run, snap.correlation, snap.pc, snap.executed
                )
            }
            InspectResponse::NotFound { run, correlation } => {
                format!(
                    "NotFound {{ run: {:?}, correlation: {} }}",
                    run, correlation
                )
            }
        }
    }
}
