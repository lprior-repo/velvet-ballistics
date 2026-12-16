use crate::keys::decode_storage_key;
use crate::snapshots::decode_snapshot_seq;
use crate::trimming::{
    TrimBlocker, TrimDiagnostic, TrimEligibility, TrimError, TrimPolicy, TrimResult, TrimStatus,
    TrimmedRunResult,
};
use crate::types::StorageKey;
use crate::{EventSeq, FjallJournal, JournalError};
use fjall::Readable;
use vb_core::RunId;

impl FjallJournal {
    pub fn latest_durable_snapshot_seq(&self, run: RunId) -> TrimResult<Option<EventSeq>> {
        let view = self.database.snapshot();
        let Some(item) = self.latest_snapshot_row(&view, run) else {
            return Ok(None);
        };
        let key = item.key()?;
        decode_snapshot_seq(key.as_ref(), run).map(Some)
    }

    /// Refuses to remove any history while cold recovery requires replay from sequence zero.
    ///
    /// # Errors
    /// Returns the applicable snapshot or retention error, or `DestructiveTrimDisabled`
    /// if any events precede the snapshot. Storage and validation failures are propagated.
    pub fn trim_events_for_run(
        &self,
        run: RunId,
        policy: TrimPolicy,
    ) -> TrimResult<TrimmedRunResult> {
        let cutoff_seq = self.trim_noop_cutoff(run, &policy)?;
        Ok(TrimmedRunResult {
            run,
            deleted_count: 0,
            cutoff_seq,
            status: TrimStatus::NoOp,
        })
    }

    /// Reports no-op results for eligible runs. Runs blocked by policy, missing
    /// snapshots, or full-journal recovery requirements are skipped.
    ///
    /// # Errors
    /// Returns storage or validation errors encountered while inspecting runs.
    pub fn trim_all_eligible_runs(&self, policy: TrimPolicy) -> TrimResult<Vec<TrimmedRunResult>> {
        let headers = self.run_headers()?;
        let mut results = Vec::new();

        for header in headers {
            match self.trim_events_for_run(header.run, policy) {
                Ok(result) => results.push(result),
                Err(
                    TrimError::NoDurableSnapshot { .. }
                    | TrimError::RetentionPolicyBlocks { .. }
                    | TrimError::DestructiveTrimDisabled { .. },
                ) => continue,
                Err(e) => return Err(e),
            }
        }

        Ok(results)
    }

    /// Reports runs that would be no-ops and why other runs cannot be trimmed.
    ///
    /// # Errors
    /// Returns storage or validation errors encountered while inspecting runs.
    pub fn trim_eligibility_diagnostic(
        &self,
        policy: TrimPolicy,
    ) -> Result<TrimDiagnostic, JournalError> {
        let headers = self.run_headers()?;
        let mut runs = Vec::new();
        let mut total_runs: u64 = 0;
        let mut eligible_runs: u64 = 0;
        let mut blocked_runs: u64 = 0;

        for header in headers {
            total_runs = total_runs.saturating_add(1);
            let run = header.run;
            match self.trim_noop_cutoff(run, &policy) {
                Ok(safe_point) => {
                    eligible_runs = eligible_runs.saturating_add(1);
                    runs.push(TrimEligibility::Eligible {
                        run,
                        safe_point,
                        events_trimmable: 0,
                    });
                }
                Err(error) => {
                    let blocker = trim_blocker(error, &policy)?;
                    blocked_runs = blocked_runs.saturating_add(1);
                    runs.push(TrimEligibility::Blocked { run, blocker });
                }
            }
        }

        Ok(TrimDiagnostic {
            runs,
            total_runs,
            eligible_runs,
            blocked_runs,
            total_events_trimmable: 0,
        })
    }

    fn trim_noop_cutoff(&self, run: RunId, policy: &TrimPolicy) -> TrimResult<EventSeq> {
        let view = self.database.snapshot();
        let snapshot = self
            .latest_snapshot_in(&view, run)?
            .ok_or(TrimError::NoDurableSnapshot { run })?;
        self.check_retention_policy(run, policy)?;
        if self.count_pre_snapshot_events(&view, run, snapshot.seq)? != 0 {
            return Err(TrimError::DestructiveTrimDisabled {
                run,
                cutoff_seq: snapshot.seq,
            });
        }
        Ok(snapshot.seq)
    }

    fn count_pre_snapshot_events(
        &self,
        view: &fjall::Snapshot,
        run: RunId,
        cutoff: EventSeq,
    ) -> TrimResult<u64> {
        let prefix = crate::keys::run_prefix_key(run)?;
        view.prefix(&self.events, prefix)
            .try_fold(0u64, |count, row| {
                let key = row.key()?;
                let seq = decode_event_seq_for_trim(key.as_ref(), run, count)?;
                Ok(if seq < cutoff {
                    count.saturating_add(1)
                } else {
                    count
                })
            })
    }
}

fn trim_blocker(error: TrimError, policy: &TrimPolicy) -> Result<TrimBlocker, JournalError> {
    match error {
        TrimError::NoDurableSnapshot { .. } => Ok(TrimBlocker::NoDurableSnapshot),
        TrimError::RetentionPolicyBlocks { .. } => Ok(TrimBlocker::RetentionPolicy {
            retain_last_n_terminal: policy.retain_last_n_terminal,
        }),
        TrimError::DestructiveTrimDisabled { .. } => Ok(TrimBlocker::DestructiveTrimDisabled),
        other => Err(other.into()),
    }
}

pub(crate) fn decode_event_seq_for_trim(
    key: &[u8],
    run: RunId,
    deleted_count: u64,
) -> TrimResult<EventSeq> {
    match decode_storage_key(key) {
        Ok(StorageKey::RunEvent { run: key_run, seq }) if key_run == run => Ok(seq),
        _ => Err(TrimError::IncompleteTrim { deleted_count }),
    }
}

#[cfg(test)]
#[path = "logic/key_guard_tests.rs"]
mod key_guard_tests;
