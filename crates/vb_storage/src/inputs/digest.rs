use crate::JournalError;
use vb_core::{SlotIdx, SlotValue, WorkflowDigest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum RunInputBinding {
    #[default]
    LegacyUnbound,
    Digest(WorkflowDigest),
}

pub fn compute_input_digest(
    inputs: &[(SlotIdx, SlotValue)],
) -> Result<WorkflowDigest, JournalError> {
    if inputs.len() > usize::from(u16::MAX) {
        return Err(JournalError::InputSchemaMismatch);
    }
    let mut canonical = Vec::new();
    canonical
        .try_reserve_exact(inputs.len())
        .map_err(JournalError::AdmissionAllocationFailed)?;
    canonical.extend_from_slice(inputs);
    canonical.sort_unstable_by_key(|(slot, _)| slot.get());
    if canonical.windows(2).any(|pair| {
        pair.first()
            .zip(pair.last())
            .is_some_and(|(a, b)| a.0 == b.0)
    }) {
        return Err(JournalError::InputSchemaMismatch);
    }
    let bytes = postcard::to_allocvec(&canonical).map_err(JournalError::PostcardEncodeFailed)?;
    Ok(WorkflowDigest::from_bytes(blake3::hash(&bytes).into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RunPolicyPin {
    Unverified,
    Pinned(WorkflowDigest),
}

#[test]
fn canonical_input_permutations() -> Result<(), Box<dyn std::error::Error>> {
    for n in 0..=64u16 {
        let mut slots: Vec<_> = (0..n)
            .map(|i| (SlotIdx::new(i), SlotValue::I64(i64::from(i))))
            .collect();
        let expected =
            WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&slots)?).into());
        slots.reverse();
        if compute_input_digest(&slots)? != expected {
            return Err("unordered slots".into());
        }
        for _ in 0..n {
            slots.rotate_left(1);
            if compute_input_digest(&slots)? != expected {
                return Err("permuted slots".into());
            }
            slots.push((SlotIdx::new(0), SlotValue::Bool(true)));
            if !matches!(
                compute_input_digest(&slots),
                Err(JournalError::InputSchemaMismatch)
            ) {
                return Err("duplicate slot".into());
            }
            slots.pop();
        }
    }
    let oversized: Vec<_> = (0..=u16::MAX)
        .map(|i| (SlotIdx::new(i), SlotValue::Bool(true)))
        .collect();
    if !matches!(
        compute_input_digest(&oversized),
        Err(JournalError::InputSchemaMismatch)
    ) {
        return Err("oversized list".into());
    }
    Ok(())
}
