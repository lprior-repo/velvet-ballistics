use super::VerifiedCompilation;
use std::num::NonZeroU16;
use vb_core::workflow::ErrorRouting;
use vb_core::{ActionId, CompiledNodeKind, StepIdx};

const MAGIC: &[u8; 8] = b"\x01\xffVBRTRY";
const GENERATION: u16 = 1;
const HEADER_BYTES: usize = 76;
const RECORD_BYTES: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RetryPlanningError {
    #[error("invalid retry planning magic")]
    Magic,
    #[error("unsupported retry planning generation {0}")]
    Generation(u16),
    #[error("invalid retry planning length")]
    Length,
    #[error("invalid retry planning count")]
    Count,
    #[error("retry planning context mismatch")]
    Binding,
    #[error("unsupported retry planning workflow profile")]
    Profile,
    #[error("retry planning owners are not canonical")]
    Owners,
    #[error("retry planning owner/action mismatch at {0:?}")]
    Owner(StepIdx),
    #[error("unsupported retry planning total {0}")]
    TotalAttempts(u16),
    #[error("retry planning allocation failed")]
    Allocation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicyRecord {
    owner: StepIdx,
    action: ActionId,
    total_attempts: NonZeroU16,
}
impl RetryPolicyRecord {
    pub fn new(owner: StepIdx, action: ActionId, total: u16) -> Result<Self, RetryPlanningError> {
        let total_attempts = NonZeroU16::new(total)
            .filter(|total| total.get() <= 10)
            .ok_or(RetryPlanningError::TotalAttempts(total))?;
        Ok(Self {
            owner,
            action,
            total_attempts,
        })
    }
    #[must_use]
    pub const fn owner(&self) -> StepIdx {
        self.owner
    }
    #[must_use]
    pub const fn action(&self) -> ActionId {
        self.action
    }
    #[must_use]
    pub const fn total_attempts(&self) -> u16 {
        self.total_attempts.get()
    }
}

#[derive(Debug)]
pub struct RetryPlanningAttachment<'a> {
    compilation: &'a VerifiedCompilation,
    policies: Vec<RetryPolicyRecord>,
}
impl<'a> RetryPlanningAttachment<'a> {
    #[must_use]
    pub const fn compilation(&self) -> &'a VerifiedCompilation {
        self.compilation
    }
    #[must_use]
    pub fn policies(&self) -> &[RetryPolicyRecord] {
        &self.policies
    }
}

pub fn encode_retry_planning(
    compilation: &VerifiedCompilation,
    policies: &[RetryPolicyRecord],
) -> Result<Vec<u8>, RetryPlanningError> {
    validate_count(compilation, policies.len())?;
    validate_profile(compilation)?;
    let mut previous = None;
    for policy in policies {
        validate_policy(compilation, policy, &mut previous)?;
    }
    let count = u16::try_from(policies.len()).map_err(|_| RetryPlanningError::Count)?;
    let length = attachment_length(policies.len())?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| RetryPlanningError::Allocation)?;
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&GENERATION.to_le_bytes());
    bytes.extend_from_slice(&count.to_le_bytes());
    bytes.extend_from_slice(&compilation.payload_digest().as_bytes());
    bytes.extend_from_slice(&compilation.action_contract_digest().as_bytes());
    for policy in policies {
        bytes.extend_from_slice(&policy.owner.get().to_le_bytes());
        bytes.extend_from_slice(&policy.action.get().to_le_bytes());
        bytes.extend_from_slice(&policy.total_attempts.get().to_le_bytes());
    }
    Ok(bytes)
}

pub fn decode_retry_planning<'a>(
    compilation: &'a VerifiedCompilation,
    bytes: &[u8],
) -> Result<RetryPlanningAttachment<'a>, RetryPlanningError> {
    if bytes.get(..8) != Some(MAGIC.as_slice()) {
        return Err(RetryPlanningError::Magic);
    }
    let generation = read_u16(bytes, 8)?;
    if generation != GENERATION {
        return Err(RetryPlanningError::Generation(generation));
    }
    let count = usize::from(read_u16(bytes, 10)?);
    validate_count(compilation, count)?;
    if bytes.len() != attachment_length(count)? {
        return Err(RetryPlanningError::Length);
    }
    if bytes.get(12..44) != Some(compilation.payload_digest().as_bytes().as_slice())
        || bytes.get(44..76) != Some(compilation.action_contract_digest().as_bytes().as_slice())
    {
        return Err(RetryPlanningError::Binding);
    }
    validate_profile(compilation)?;
    let mut policies = Vec::new();
    policies
        .try_reserve_exact(count)
        .map_err(|_| RetryPlanningError::Allocation)?;
    let records = bytes
        .get(HEADER_BYTES..)
        .ok_or(RetryPlanningError::Length)?;
    let mut previous = None;
    for record in records.chunks_exact(RECORD_BYTES) {
        let policy = RetryPolicyRecord::new(
            StepIdx::new(read_u16(record, 0)?),
            ActionId::new(read_u16(record, 2)?),
            read_u16(record, 4)?,
        )?;
        validate_policy(compilation, &policy, &mut previous)?;
        policies.push(policy);
    }
    Ok(RetryPlanningAttachment {
        compilation,
        policies,
    })
}

fn attachment_length(count: usize) -> Result<usize, RetryPlanningError> {
    count
        .checked_mul(RECORD_BYTES)
        .and_then(|n| n.checked_add(HEADER_BYTES))
        .ok_or(RetryPlanningError::Length)
}
fn read_u16(bytes: &[u8], start: usize) -> Result<u16, RetryPlanningError> {
    let end = start.checked_add(2).ok_or(RetryPlanningError::Length)?;
    let pair = bytes.get(start..end).ok_or(RetryPlanningError::Length)?;
    let pair = <[u8; 2]>::try_from(pair).map_err(|_| RetryPlanningError::Length)?;
    Ok(u16::from_le_bytes(pair))
}
fn validate_count(
    compilation: &VerifiedCompilation,
    count: usize,
) -> Result<(), RetryPlanningError> {
    if count == 0
        || count > usize::from(u16::MAX)
        || count > usize::from(compilation.workflow().node_count())
    {
        return Err(RetryPlanningError::Count);
    }
    Ok(())
}
fn validate_profile(compilation: &VerifiedCompilation) -> Result<(), RetryPlanningError> {
    let workflow = compilation.workflow();
    if workflow.entry() != StepIdx::new(0) {
        return Err(RetryPlanningError::Profile);
    }
    for raw in 0..workflow.node_count() {
        let node = workflow
            .node(StepIdx::new(raw))
            .ok_or(RetryPlanningError::Profile)?;
        if node.id != StepIdx::new(raw) || node.routing.error != ErrorRouting::None {
            return Err(RetryPlanningError::Profile);
        }
        let next = raw.checked_add(1).ok_or(RetryPlanningError::Profile)?;
        match &node.kind {
            CompiledNodeKind::Finish { .. }
                if next == workflow.node_count() && node.routing.next.step().is_none() => {}
            CompiledNodeKind::Nop
            | CompiledNodeKind::SetConst { .. }
            | CompiledNodeKind::Copy { .. }
            | CompiledNodeKind::EvalExpr { .. }
            | CompiledNodeKind::BuildObject { .. }
            | CompiledNodeKind::BuildList { .. }
            | CompiledNodeKind::Do { .. }
                if next < workflow.node_count()
                    && node.routing.next.step() == Some(StepIdx::new(next)) => {}
            _ => return Err(RetryPlanningError::Profile),
        }
    }
    Ok(())
}
fn validate_policy(
    compilation: &VerifiedCompilation,
    policy: &RetryPolicyRecord,
    previous: &mut Option<StepIdx>,
) -> Result<(), RetryPlanningError> {
    if previous.is_some_and(|owner| owner >= policy.owner) {
        return Err(RetryPlanningError::Owners);
    }
    let node = compilation
        .workflow()
        .node(policy.owner)
        .ok_or(RetryPlanningError::Owner(policy.owner))?;
    if !matches!(node.kind, CompiledNodeKind::Do { action, .. } if action == policy.action) {
        return Err(RetryPlanningError::Owner(policy.owner));
    }
    *previous = Some(policy.owner);
    Ok(())
}

#[cfg(test)]
#[path = "retry_generation_tests.rs"]
mod tests;
