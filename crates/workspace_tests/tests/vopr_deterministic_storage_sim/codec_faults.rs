//! Codec-level fault injection helpers for the deterministic storage simulator:
//! representative event sampling and in-range byte/bit corruption.

use super::model::encode_slot_value;
use super::*;

use vb_core::{ActionId, SlotIdx, StepIdx};
use vb_storage::JournalEvent;

pub(crate) fn sample_codec_event(seed: u64, rng: &mut StdRng) -> SimResult<JournalEvent> {
    let run = RunId::new(seed.saturating_add(1));
    let seq = EventSeq::new(rng.random_range(0u64..10_000u64));
    let step = StepIdx::new(rng.random_range(0u16..512u16));
    let slot = SlotIdx::new(rng.random_range(0u16..512u16));
    let action = ActionId::new(rng.random_range(1u16..512u16));
    let attempt = rng.random_range(1u16..=8u16);

    let variant = rng.random_range(0u8..12u8);
    let event = match variant {
        0 => JournalEvent::RunAccepted {
            run,
            seq,
            workflow: random_digest(rng),
        },
        1 => JournalEvent::StepStarted {
            run,
            seq,
            step,
            attempt,
        },
        2 => JournalEvent::StepSucceeded {
            run,
            seq,
            step,
            output: slot,
        },
        3 => JournalEvent::StepFailed {
            run,
            seq,
            step,
            attempt,
        },
        4 => JournalEvent::SlotWrittenEvent {
            run,
            seq,
            slot,
            value: encode_slot_value(rng)?,
            extra: None,
            attempt,
        },
        5 => JournalEvent::ActionScheduled {
            run,
            seq,
            step,
            action,
            attempt,
        },
        6 => JournalEvent::ActionCompletedEvent {
            run,
            seq,
            step,
            action,
            attempt,
        },
        7 => JournalEvent::ActionFailedEvent {
            run,
            seq,
            step,
            action,
            attempt,
        },
        8 => JournalEvent::WaitScheduledEvent {
            run,
            seq,
            step,
            attempt,
        },
        9 => JournalEvent::WaitResolvedEvent {
            run,
            seq,
            step,
            attempt,
        },
        10 => JournalEvent::RunFinished {
            run,
            seq,
            result: slot,
            attempt,
        },
        _ => JournalEvent::RunCancelled {
            run,
            seq,
            attempt,
            reason: if rng.random_bool(0.5) {
                Some(format!("fault-sim-seed-{seed}"))
            } else {
                None
            },
        },
    };
    Ok(event)
}

pub(crate) fn flip_one_byte_in_range(
    original: &[u8],
    start: usize,
    end: usize,
    rng: &mut StdRng,
) -> SimResult<Vec<u8>> {
    ensure(start < end && end <= original.len(), || {
        format!(
            "invalid flip range {start}..{end} for len {}",
            original.len()
        )
    })?;
    let mut corrupted = original.to_vec();
    let idx = rng.random_range(start..end);
    let bit_shift = rng.random_range(0u8..8u8);
    let mask = 1u8.checked_shl(u32::from(bit_shift)).unwrap_or(1u8);
    if let Some(slot) = corrupted.get_mut(idx) {
        *slot ^= mask;
    }
    Ok(corrupted)
}
