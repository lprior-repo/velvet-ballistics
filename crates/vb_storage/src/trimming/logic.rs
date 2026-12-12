use crate::keys::decode_storage_key;
use crate::trimming::helpers::snapshot_prefix_key;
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
        let prefix_key = snapshot_prefix_key(run);
        let Some(item) = self.run_snapshot.prefix(prefix_key).next_back() else {
            return Ok(None);
        };
        let (key, _) = item.into_inner().map_err(TrimError::from)?;
        decode_snapshot_seq_for_trim(key.as_ref(), run).map(Some)
    }

    pub fn trim_events_for_run(
        &self,
        run: RunId,
        policy: TrimPolicy,
    ) -> TrimResult<TrimmedRunResult> {
        let Some(cutoff_seq) = self.latest_durable_snapshot_seq(run)? else {
            return Err(TrimError::NoDurableSnapshot { run });
        };

        match self.snapshot(run, cutoff_seq)? {
            Some(_) => {}
            None => return Err(TrimError::NoDurableSnapshot { run }),
        }

        self.check_retention_policy(run, &policy)?;

        let prefix_key = crate::keys::run_prefix_key(run)?;
        let mut batch = self
            .database
            .batch()
            .durability(Some(fjall::PersistMode::SyncAll));
        let mut deleted_count: u64 = 0;

        let mut key_buf: Vec<u8> = Vec::with_capacity(64);
        for item in self.events.prefix(prefix_key) {
            let key = item.key().map_err(TrimError::from)?;
            let seq = decode_event_seq_for_trim(key.as_ref(), run, deleted_count)?;

            if seq < cutoff_seq {
                key_buf.clear();
                key_buf.extend_from_slice(key.as_ref());
                batch.remove(&self.events, key_buf.as_slice());
                deleted_count = deleted_count.saturating_add(1);
            }
        }

        if deleted_count == 0 {
            return Ok(TrimmedRunResult {
                run,
                deleted_count: 0,
                cutoff_seq,
                status: TrimStatus::NoOp,
            });
        }

        batch.commit()?;

        Ok(TrimmedRunResult {
            run,
            deleted_count,
            cutoff_seq,
            status: TrimStatus::Trimmed,
        })
    }

    pub fn trim_all_eligible_runs(&self, policy: TrimPolicy) -> TrimResult<Vec<TrimmedRunResult>> {
        let headers = self.run_headers()?;
        let mut results = Vec::new();

        for header in headers {
            match self.trim_events_for_run(header.run, policy) {
                Ok(result) => results.push(result),
                Err(TrimError::NoDurableSnapshot { .. }) => continue,
                Err(TrimError::RetentionPolicyBlocks { .. }) => continue,
                Err(e) => return Err(e),
            }
        }

        Ok(results)
    }

    pub fn trim_eligibility_diagnostic(
        &self,
        policy: TrimPolicy,
    ) -> Result<TrimDiagnostic, JournalError> {
        let headers = self.run_headers()?;
        let mut runs = Vec::new();
        let mut total_runs: u64 = 0;
        let mut eligible_runs: u64 = 0;
        let mut blocked_runs: u64 = 0;
        let mut total_events_trimmable: u64 = 0;

        for header in headers {
            total_runs = total_runs.saturating_add(1);

            let safe_point = match self.latest_durable_snapshot_seq(header.run) {
                Ok(Some(seq)) => seq,
                Ok(None) => {
                    blocked_runs = blocked_runs.saturating_add(1);
                    runs.push(TrimEligibility::Blocked {
                        run: header.run,
                        blocker: TrimBlocker::NoDurableSnapshot,
                    });
                    continue;
                }
                Err(e) => {
                    return Err(JournalError::from(e));
                }
            };

            if self.snapshot(header.run, safe_point)?.is_none() {
                blocked_runs = blocked_runs.saturating_add(1);
                runs.push(TrimEligibility::Blocked {
                    run: header.run,
                    blocker: TrimBlocker::NoDurableSnapshot,
                });
                continue;
            }

            match self.check_retention_policy(header.run, &policy) {
                Ok(()) => {}
                Err(TrimError::RetentionPolicyBlocks { .. }) => {
                    blocked_runs = blocked_runs.saturating_add(1);
                    runs.push(TrimEligibility::Blocked {
                        run: header.run,
                        blocker: TrimBlocker::RetentionPolicy {
                            retain_last_n_terminal: policy.retain_last_n_terminal,
                        },
                    });
                    continue;
                }
                Err(e) => return Err(JournalError::from(e)),
            }

            let events_trimmable = self.count_trimmable_events(header.run, safe_point)?;

            eligible_runs = eligible_runs.saturating_add(1);
            total_events_trimmable = total_events_trimmable.saturating_add(events_trimmable);

            runs.push(TrimEligibility::Eligible {
                run: header.run,
                safe_point,
                events_trimmable,
            });
        }

        Ok(TrimDiagnostic {
            runs,
            total_runs,
            eligible_runs,
            blocked_runs,
            total_events_trimmable,
        })
    }

    fn count_trimmable_events(
        &self,
        run: RunId,
        safe_point: EventSeq,
    ) -> Result<u64, JournalError> {
        let prefix_key = crate::keys::run_prefix_key(run)?;
        let snap = self.database.snapshot();
        let mut count: u64 = 0;

        for item in snap.prefix(&self.events, prefix_key) {
            let key = item.key().map_err(JournalError::from)?;
            let seq =
                decode_event_seq_for_trim(key.as_ref(), run, count).map_err(JournalError::from)?;

            if seq < safe_point {
                count = count.saturating_add(1);
            }
        }

        Ok(count)
    }
}

fn decode_snapshot_seq_for_trim(key: &[u8], run: RunId) -> TrimResult<EventSeq> {
    match decode_storage_key(key) {
        Ok(StorageKey::RunSnapshot { run: key_run, seq }) if key_run == run => Ok(seq),
        _ => Err(TrimError::IncompleteTrim { deleted_count: 0 }),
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
