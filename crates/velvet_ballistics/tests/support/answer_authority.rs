use vb_core::{CapabilitySet, RunId, RuntimePolicy, SlotIdx, StepIdx};
use vb_storage::{AcceptedArtifact, EventSeq, JournalEvent, RunInputBinding, RunPolicyPin};

pub(super) const BOUNDARY: EventSeq = EventSeq::new(2);
pub(super) const ANSWER_SLOT: SlotIdx = SlotIdx::new(1);

pub(super) fn artifact() -> Result<AcceptedArtifact, Box<dyn std::error::Error>> {
    let plan = vb_compile::compile_workflow(
        b"version: velvet-ballistics/v1
name: lifecycle_ask
when: {manual: {}}
steps:
  - id: seed
    set: {output: seed, value: '42'}
  - id: response
    ask: {prompt: '$seed'}
  - id: done
    finish: {result: '$step.response'}
",
    )?;
    Ok(vb_storage::admission::prepare_compiled_artifact(
        &plan,
        RuntimePolicy::Journaled,
        &[],
    )?)
}

pub(super) fn history(run: RunId, artifact: &AcceptedArtifact) -> Vec<JournalEvent> {
    vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: artifact.source_digest,
        },
        JournalEvent::RunAdmission {
            run,
            seq: EventSeq::new(1),
            artifact_digest: artifact.digest,
            input_digest: RunInputBinding::LegacyUnbound,
            policy_pin: RunPolicyPin::Pinned(artifact.policy_digest),
            granted_capabilities: CapabilitySet::empty(),
            policy: RuntimePolicy::Journaled,
        },
        JournalEvent::AskScheduledEvent {
            run,
            seq: BOUNDARY,
            step: StepIdx::new(1),
            attempt: 1,
        },
    ]
}
