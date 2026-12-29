use super::*;

impl Runtime {
    pub(super) fn recover_owned_seed_evidence(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<Option<RecoveredSeedEvidence>> {
        let input_store = retained_inputs.store_checkpoint();
        if !routed_a_failure(events)
            && !is_owned_replay_candidate(workflow, retained_inputs, input_store.as_ref())
        {
            return Ok(None);
        }
        Self::replay_owned_seed_evidence(events, workflow, retained_inputs, input_store.as_ref())
    }

    fn replay_owned_seed_evidence(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        retained_inputs: &crate::recovery::RecoveredRetainedInputs,
        input_store: Option<&vb_core::value_store::ValueStoreCheckpointV1>,
    ) -> RuntimeResult<Option<RecoveredSeedEvidence>> {
        let Some(evidence) = vb_storage::recovery::replay_owned_for_each_with_collect_snapshots(
            events,
            workflow,
            retained_inputs.initial_inputs(),
            input_store,
        )
        .map_err(|error| RuntimeError::Recovery {
            error: error.to_string(),
        })?
        else {
            return Ok(None);
        };
        Self::replayed_seed_evidence(events, workflow, evidence).map(Some)
    }

    /// A run that a tick left between two steps.
    pub(super) fn recover_between_steps(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    ) -> RuntimeResult<Option<RecoveredSeedEvidence>> {
        vb_storage::recovery::replay_between_steps(
            events,
            workflow,
            retained_inputs.initial_inputs(),
            retained_inputs.store_checkpoint().as_ref(),
        )
        .map(|evidence| Self::replayed_seed_evidence(events, workflow, evidence))
        .transpose()
    }

    pub(in crate::runtime) fn replayed_seed_evidence(
        events: &[vb_storage::JournalEvent],
        workflow: &CompiledWorkflow,
        evidence: vb_storage::recovery::OwnedForEachReplayWithCollectSnapshots,
    ) -> RuntimeResult<RecoveredSeedEvidence> {
        Self::validate_replayed_collect_snapshots(events, workflow, &evidence.collect_snapshots)?;
        let replay = evidence.replay;
        Ok(RecoveredSeedEvidence::replayed(
            replay.product,
            replay.frame,
            Some(replay.store),
        ))
    }
}

fn routed_a_failure(events: &[vb_storage::JournalEvent]) -> bool {
    events
        .iter()
        .any(|event| matches!(event, vb_storage::JournalEvent::StepFailed { .. }))
}

fn is_owned_replay_candidate(
    workflow: &CompiledWorkflow,
    retained_inputs: &crate::recovery::RecoveredRetainedInputs,
    input_store: Option<&vb_core::value_store::ValueStoreCheckpointV1>,
) -> bool {
    let controls = vb_storage::recovery::is_owned_for_each_contract(workflow);
    let inputs = !controls
        && vb_storage::recovery::is_owned_input_replay_contract(
            workflow,
            retained_inputs.initial_inputs(),
            input_store,
        );
    // Preserve the original short circuit: the scan is a fallback only.
    let retry = !controls
        && !inputs
        && (0..workflow.node_count()).any(|raw| {
            workflow
                .node(vb_core::StepIdx::new(raw))
                .is_some_and(|node| {
                    recovery_owned_candidate::immediate(
                        matches!(node.kind, vb_core::CompiledNodeKind::Do { .. }),
                        node.retry.map(|policy| policy.delay_ms),
                    )
                })
        });
    recovery_owned_candidate::eligible(controls, inputs, retry)
}

#[path = "owned/recovery_owned_candidate.rs"]
mod recovery_owned_candidate;

#[cfg(test)]
#[path = "owned/recovery_owned_candidate_tests.rs"]
mod recovery_owned_candidate_tests;
