#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisteredExecutionMode {
    Live,
    ReconcileOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunState {
    pub registered_execution: RegisteredExecutionMode,
    pub frame: RunFrame,
    pub run_attempt: NonZeroU16,
    pub workflow: CompiledWorkflow,
    pub store: ValueStore,
    pub action_attempts: Box<[u16]>,
    pub admission: Option<crate::admission::RunAdmission>,
    pub run_started_millis: Option<u64>,
    pub collect_states: CollectStates,
    pub journal_bytes_written: u64,
    pub action_contracts: Box<[ActionContract]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectSnapshot {
    pub run: RunId,
    pub correlation: u64,
    pub pc: StepIdx,
    pub executed: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum InspectResponse {
    Found(InspectSnapshot),
    NotFound {
        run: RunId,
        correlation: u64,
    },
}


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnregisterOutcome {
    Unregistered,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterOverlapOutcome {
    Conflict,
    Replaced {
        old_epoch: u64,
        new_epoch: u64,
    },
}

#[derive(Debug)]
pub struct InspectHandle {
    run: RunId,
    epoch: u64,
    registry: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<RunId, u64>>>,
}

impl InspectHandle {
    #[must_use]
    pub fn run(&self) -> RunId {
        self.run
    }

    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

impl Drop for InspectHandle {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.registry.lock() {
            if let Some(current_epoch) = guard.get(&self.run)
                && *current_epoch == self.epoch
            {
                guard.remove(&self.run);
            }
        }
    }
}
