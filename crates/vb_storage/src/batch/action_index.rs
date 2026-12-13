#![forbid(unsafe_code)]

use crate::{
    error::JournalError, events::JournalEvent, index_records, journal::FjallJournal,
    keys::index_action_key,
};
use vb_core::{ActionId, RunId, StepIdx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingActionIndexOp {
    Insert {
        action: ActionId,
        run: RunId,
        step: StepIdx,
    },
    Remove {
        action: ActionId,
        run: RunId,
        step: StepIdx,
    },
}

fn pending_action_index_op_for(event: &JournalEvent) -> Option<PendingActionIndexOp> {
    match event {
        JournalEvent::ActionScheduled {
            action, run, step, ..
        } => Some(PendingActionIndexOp::Insert {
            action: *action,
            run: *run,
            step: *step,
        }),
        JournalEvent::ActionScheduledTicket { ticket, .. } => Some(PendingActionIndexOp::Insert {
            action: ticket.action,
            run: ticket.run,
            step: ticket.step,
        }),
        JournalEvent::ActionCompletedEvent {
            action, run, step, ..
        }
        | JournalEvent::ActionFailedEvent {
            action, run, step, ..
        } => Some(PendingActionIndexOp::Remove {
            action: *action,
            run: *run,
            step: *step,
        }),
        JournalEvent::ActionCompletedEnvelope { ticket, .. }
        | JournalEvent::ActionAbandoned { ticket, .. } => Some(PendingActionIndexOp::Remove {
            action: ticket.action,
            run: ticket.run,
            step: ticket.step,
        }),
        _ => None,
    }
}

impl FjallJournal {
    pub(crate) fn stage_recovery_index_ops(
        &self,
        batch: &mut fjall::OwnedWriteBatch,
        event: &JournalEvent,
    ) -> Result<(), JournalError> {
        self.stage_pending_action_index_op(batch, event)
    }

    pub(crate) fn stage_pending_action_index_op(
        &self,
        batch: &mut fjall::OwnedWriteBatch,
        event: &JournalEvent,
    ) -> Result<(), JournalError> {
        let Some(op) = pending_action_index_op_for(event) else {
            return Ok(());
        };
        match op {
            PendingActionIndexOp::Insert { action, run, step } => {
                let key = index_action_key(action, run, step)?;
                batch.insert(
                    &self.index_action,
                    key,
                    index_records::action_value(action, run)?,
                );
                Ok(())
            }
            PendingActionIndexOp::Remove { action, run, step } => {
                let key = index_action_key(action, run, step)?;
                batch.remove(&self.index_action, key);
                Ok(())
            }
        }
    }
}
