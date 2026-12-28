use vb_core::CompiledWorkflow;
use vb_core::ids::{ActionId, WorkflowDigest};

use super::super::RecoveredPendingActionTicket;
use super::rows::PendingTickets;
use crate::RuntimeResult;

pub(crate) fn pending_action_ticket_from_events(
    seed: &vb_storage::recovery::RecoveryFrameSeed,
    events: &[vb_storage::JournalEvent],
    workflow: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<Option<RecoveredPendingActionTicket>> {
    let mut tickets = PendingTickets::default();
    for event in events {
        tickets.push(
            event,
            seed.summary.run,
            workflow,
            expected_action_abi_digests,
        );
    }
    tickets.pending(&seed.pending_actions)
}
