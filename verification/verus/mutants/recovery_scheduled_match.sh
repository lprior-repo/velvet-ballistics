kernel_mutant recovery_scheduled_match vb_storage/src/recovery/types/replay/recovery_scheduled_match.rs \
    'Some(ticket && output && abi)' 'Some(ticket && output)' 'accept a different action ABI'
kernel_mutant recovery_scheduled_match vb_storage/src/recovery/types/replay/recovery_scheduled_match.rs \
    'None => true,' 'None => false,' 'reject an unscheduled failure'
caller_mutant vb_storage/src/recovery/types/replay.rs \
    'held.action_abi_digest == action_abi_digest,' 'true,' require_scheduled_ticket 'discard ABI evidence'
caller_mutant vb_storage/src/recovery/types/replay.rs \
    '.map(|row| row.ticket.attempt);' '.map(|row| row.ticket.run_attempt);' require_failed_attempt_matches_schedule 'use run attempt for failure'
caller_mutant vb_storage/src/recovery/types/replay.rs \
    'resolution::resolved(&self.completed, &self.failed,' 'resolution::resolved(&self.completed, &self.completed,' is_resolved 'forget failed resolutions'
