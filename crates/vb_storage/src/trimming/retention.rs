use crate::trimming::logic::decode_event_seq_for_trim;
use crate::trimming::{TrimError, TrimPolicy, TrimResult};
use crate::{FjallJournal, JournalError};
use fjall::Readable;
use vb_core::RunId;

impl FjallJournal {
    pub(crate) fn has_terminal_event(&self, run: RunId) -> TrimResult<bool> {
        let prefix = crate::keys::run_prefix_key(run)?;
        let snap = self.database.snapshot();

        let mut terminal = false;
        let mut newest_attempt = 1;
        for item in snap.prefix(&self.events, prefix) {
            let (key, value) = item.into_inner().map_err(TrimError::from)?;
            let key_seq = decode_event_seq_for_trim(key.as_ref(), run, 0)?;
            let (envelope, event) = crate::codec::decode_journal_event(
                value.as_ref(),
                crate::constants::MAGIC_JOURNAL_EVENT,
                crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            )
            .map_err(TrimError::from)?;
            if key_seq.get() != envelope.sequence || key_seq != event.seq() {
                return Err(JournalError::ReplayKeyMismatch {
                    run,
                    key_seq: key_seq.get(),
                    payload_seq: event.seq().get(),
                }
                .into());
            }
            crate::codec::validate_replayed_event(run, event.seq(), &event)
                .map_err(TrimError::from)?;
            // Match startup's forward scan. Action retries and the next-attempt
            // number on a checkpoint do not advance the run attempt.
            let attempt = crate::recovery::run_attempt(std::slice::from_ref(&event));
            newest_attempt = newest_attempt.max(attempt);
            if let Some(over) = crate::journal::startup_discovery::terminal_update(&event)
                && (!over || attempt == newest_attempt)
            {
                terminal = over;
            }
        }
        Ok(terminal)
    }

    pub(crate) fn check_retention_policy(&self, run: RunId, policy: &TrimPolicy) -> TrimResult<()> {
        if policy.retain_last_n_terminal == 0 {
            return Ok(());
        }

        if !self.has_terminal_event(run)? {
            return Ok(());
        }

        let Some(header) = self.run_header(run).map_err(TrimError::from)? else {
            return Ok(());
        };

        let all_headers = self.run_headers().map_err(TrimError::from)?;
        let mut terminal_runs: Vec<(RunId, u64)> = Vec::new();

        for h in all_headers {
            if h.workflow_id != header.workflow_id {
                continue;
            }
            if self.has_terminal_event(h.run)? {
                terminal_runs.push((h.run, h.accepted_at_ms));
            }
        }

        terminal_runs.sort_by_key(|(_, ts)| std::cmp::Reverse(*ts));

        let position = terminal_runs
            .iter()
            .position(|(r, _)| *r == run)
            .unwrap_or(terminal_runs.len());

        let retain_count = usize::try_from(policy.retain_last_n_terminal).unwrap_or(usize::MAX);
        if position < retain_count {
            return Err(TrimError::RetentionPolicyBlocks { run });
        }

        Ok(())
    }
}
