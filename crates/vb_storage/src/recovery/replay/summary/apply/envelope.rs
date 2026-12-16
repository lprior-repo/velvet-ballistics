#![forbid(unsafe_code)]

use crate::recovery::types::{
    ActionReplayEffect, RecoveredSlotEntry, RecoveredStepState, RecoveryResult,
};
use vb_core::WorkflowDigest;
use vb_core::{ActionTicket, RunId, SlotIdx, Taint};

use super::super::accumulator::FrameSeedAccumulator;
use super::super::hydrate::max_slot;

#[derive(Clone, Copy)]
pub(crate) struct ActionCompletionEnvelopeApply<'a> {
    pub(crate) seq: crate::EventSeq,
    pub(crate) run: RunId,
    pub(crate) ticket: ActionTicket,
    pub(crate) output: SlotIdx,
    pub(crate) outcome: crate::DurableActionOutcome,
    pub(crate) value: &'a [u8],
    pub(crate) encoded_len: u32,
    pub(crate) taint: Taint,
    pub(crate) value_digest: [u8; 32],
    pub(crate) action_abi_digest: WorkflowDigest,
}

impl FrameSeedAccumulator {
    pub(crate) fn record_action_completion_envelope(
        mut self,
        envelope: ActionCompletionEnvelopeApply<'_>,
    ) -> RecoveryResult<Self> {
        let verified_digest = verify_action_envelope_digest_for_apply(
            envelope.run,
            envelope.ticket,
            envelope.outcome,
            envelope.value,
            envelope.encoded_len,
            envelope.value_digest,
        )?;
        self.action_tracker.require_scheduled_ticket(
            envelope.ticket,
            envelope.output,
            envelope.action_abi_digest,
        )?;
        let effect = self.action_tracker.mark_completed_envelope_effect(
            envelope.ticket,
            envelope.output,
            envelope.encoded_len,
            envelope.taint,
            verified_digest,
            envelope.action_abi_digest,
        )?;
        if effect == ActionReplayEffect::Duplicate {
            return Ok(self);
        }
        self.summary.actions_resolved = self.summary.actions_resolved.saturating_add(1);
        self.summary.steps_succeeded = self.summary.steps_succeeded.saturating_add(1);
        self.summary.slots_written = self.summary.slots_written.saturating_add(1);
        self.pending_actions
            .remove(&(envelope.ticket.action, envelope.ticket.step));
        self.record_step(envelope.ticket.step, RecoveredStepState::Succeeded)
            .record_last_succeeded(envelope.ticket.step)
            .record_envelope_slot(envelope)
    }

    fn record_envelope_slot(
        mut self,
        envelope: ActionCompletionEnvelopeApply<'_>,
    ) -> RecoveryResult<Self> {
        let slot = envelope.output;
        let taint = envelope.taint;
        let value = crate::recovery::hydrate_support::decode_action_envelope_slot(
            envelope.ticket,
            slot,
            envelope.value,
        )?;
        self.max_slot_idx = max_slot(self.max_slot_idx, slot);
        let entry = RecoveredSlotEntry { slot, value, taint };
        self.capture_slot(envelope.seq, entry);
        if let Some(results) = &mut self.action_results {
            let key = (envelope.ticket.action, envelope.ticket.step);
            results.insert(key, entry);
        }
        Ok(self)
    }
}

fn verify_action_envelope_digest_for_apply(
    run: RunId,
    ticket: vb_core::ActionTicket,
    outcome: crate::DurableActionOutcome,
    value: &[u8],
    encoded_len: u32,
    value_digest: [u8; 32],
) -> RecoveryResult<[u8; 32]> {
    crate::recovery::hydrate_support::verified_action_envelope_digest(
        run,
        ticket,
        outcome,
        value,
        encoded_len,
        value_digest,
    )
}
