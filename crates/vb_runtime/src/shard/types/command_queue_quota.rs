impl ShardCommandQueue {
    pub(crate) fn enqueue_with_reservation(
        &self,
        cmd: ShardCommand,
        limit: Option<u32>,
        quota_candidate: Option<PendingQuotaReservation>,
        quota_ledger: Option<&crate::quota::SharedQuotaLedger>,
    ) -> RuntimeResult<()> {
        self.enqueue_ticketed(cmd, limit, quota_candidate, quota_ledger, None)
    }

    pub(crate) fn enqueue_ticketed(
        &self,
        cmd: ShardCommand,
        limit: Option<u32>,
        quota_candidate: Option<PendingQuotaReservation>,
        quota_ledger: Option<&crate::quota::SharedQuotaLedger>,
        ticket: Option<u64>,
    ) -> RuntimeResult<()> {
        self.require_unfenced()?;
        let run = cmd.run_id();
        let submit_run = pending_submit_run(&cmd);
        let submit_depth = submit_depth(&cmd);
        let mut indexes = self.lock_indexes();
        let quota = pending_quota(submit_run, &indexes.submissions, quota_candidate);
        let update = indexes.plan(run, limit, submit_depth, submit_run)?;
        let push = PendingQueuePush::reserve(cmd, ticket, quota, quota_ledger)?;
        self.push_reserved(push, &mut indexes, update)
    }

    fn push_reserved(
        &self,
        push: PendingQueuePush<'_>,
        indexes: &mut PendingQueueIndexes<'_>,
        update: PendingIndexUpdate,
    ) -> RuntimeResult<()> {
        match self.inner.push(QueuedShardCommand {
            command: push.command,
            ticket: push.ticket,
            quota: push.quota,
        }) {
            Ok(()) => {
                indexes.update(update);
                Ok(())
            }
            Err(_) => {
                self.rollback_reservation(crate::RuntimeError::QueueFull, push.quota, push.ledger)
            }
        }
    }

    fn rollback_reservation(
        &self,
        error: crate::RuntimeError,
        reservation: Option<PendingQuotaReservation>,
        ledger: Option<&crate::quota::SharedQuotaLedger>,
    ) -> RuntimeResult<()> {
        let Some(reservation) = reservation else {
            return Err(error);
        };
        let rollback = ledger.map_or_else(
            || {
                Err(crate::RuntimeError::ResourceAccountingUnderflow {
                    resource: "pending_quota_ledger_missing",
                })
            },
            |ledger| ledger.release(reservation.tenant, reservation.cost_units),
        );
        match rollback {
            Ok(()) => Err(error),
            Err(rollback) => Err(crate::RuntimeError::rollback_failed(
                "pending_submission_quota",
                error,
                rollback,
            )),
        }
    }

    fn lock_indexes(&self) -> PendingQueueIndexes<'_> {
        PendingQueueIndexes {
            pending: Self::lock_or_recover(&self.pending),
            admitted: Self::lock_or_recover(&self.admitted_depth),
            submissions: Self::lock_or_recover(&self.pending_submissions),
        }
    }
}

fn submit_depth(command: &ShardCommand) -> Option<(RunId, u32)> {
    match command {
        ShardCommand::Submit { run, workflow, .. }
        | ShardCommand::SubmitWithLifetimeCap { run, workflow, .. }
        | ShardCommand::SubmitPrePersisted { run, workflow, .. }
        | ShardCommand::SubmitWithInputs { run, workflow, .. }
        | ShardCommand::SubmitWithContracts { run, workflow, .. }
        | ShardCommand::SubmitWithInputsAndContracts { run, workflow, .. }
        | ShardCommand::SubmitTenantScoped { run, workflow, .. }
        | ShardCommand::SubmitTenantWithInputsAndContracts { run, workflow, .. } => {
            vb_core::budget::AggregateResourceBudget::from_workflow(workflow)
                .ok()
                .map(|budget| (*run, budget.max_queue_depth))
        }
        _ => None,
    }
}

fn pending_quota(
    submit_run: Option<RunId>,
    submissions: &indexmap::IndexMap<RunId, u32>,
    candidate: Option<PendingQuotaReservation>,
) -> Option<PendingQuotaReservation> {
    match submit_run {
        Some(run) if submissions.contains_key(&run) => None,
        _ => candidate,
    }
}

struct PendingQueueIndexes<'a> {
    pending: crate::sync::MutexGuard<'a, indexmap::IndexMap<RunId, u32>>,
    admitted: crate::sync::MutexGuard<'a, indexmap::IndexMap<RunId, u32>>,
    submissions: crate::sync::MutexGuard<'a, indexmap::IndexMap<RunId, u32>>,
}

struct PendingQueuePush<'a> {
    ticket: Option<u64>,
    command: ShardCommand,
    quota: Option<PendingQuotaReservation>,
    ledger: Option<&'a crate::quota::SharedQuotaLedger>,
}

impl<'a> PendingQueuePush<'a> {
    fn reserve(
        command: ShardCommand,
        ticket: Option<u64>,
        quota: Option<PendingQuotaReservation>,
        ledger: Option<&'a crate::quota::SharedQuotaLedger>,
    ) -> RuntimeResult<Self> {
        reserve_queued_quota(quota, ledger)?;
        Ok(Self {
            command,
            ticket,
            quota,
            ledger,
        })
    }
}

struct PendingIndexUpdate {
    pending: Option<(RunId, u32)>,
    admitted_depth: Option<(RunId, u32)>,
    submission: Option<(RunId, u32)>,
}

impl PendingQueueIndexes<'_> {
    fn remove_command(&mut self, command: &ShardCommand) {
        if let Some(run) = command.run_id() {
            self.remove_pending(run);
        }
        if let Some(run) = pending_submit_run(command) {
            self.remove_submission(run);
        }
    }

    fn remove_pending(&mut self, run: RunId) {
        let Some(count) = self.pending.get_mut(&run) else {
            return;
        };
        if let Some(left) = super::queue_depth::one_less(*count) {
            *count = left;
        } else {
            let _removed = self.pending.swap_remove(&run);
            let _removed = self.admitted.swap_remove(&run);
        }
    }

    fn remove_submission(&mut self, run: RunId) {
        let Some(count) = self.submissions.get_mut(&run) else {
            return;
        };
        if let Some(left) = super::queue_depth::one_less(*count) {
            *count = left;
        } else {
            let _removed = self.submissions.swap_remove(&run);
        }
    }

    fn plan(
        &self,
        run: Option<RunId>,
        limit: Option<u32>,
        submit_depth: Option<(RunId, u32)>,
        submit_run: Option<RunId>,
    ) -> RuntimeResult<PendingIndexUpdate> {
        Ok(PendingIndexUpdate {
            pending: self.next_pending(run, limit, submit_depth)?,
            admitted_depth: self.next_admitted_depth(run, limit, submit_depth),
            submission: self.next_submission(submit_run)?,
        })
    }

    fn next_admitted_depth(
        &self,
        run: Option<RunId>,
        limit: Option<u32>,
        submit_depth: Option<(RunId, u32)>,
    ) -> Option<(RunId, u32)> {
        let run = run?;
        self.effective_limit(run, limit, submit_depth)
            .map(|depth| (run, depth))
    }

    fn next_pending(
        &self,
        run: Option<RunId>,
        limit: Option<u32>,
        submit_depth: Option<(RunId, u32)>,
    ) -> RuntimeResult<Option<(RunId, u32)>> {
        let Some(run) = run else {
            return Ok(None);
        };
        let limit = self.effective_limit(run, limit, submit_depth);
        let pending = self.pending.get(&run).copied().unwrap_or(0);
        super::queue_depth::one_more(pending, limit)
            .map(|count| Some((run, count)))
            .ok_or(crate::RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending,
                limit: limit.unwrap_or(pending),
            })
    }

    fn effective_limit(
        &self,
        run: RunId,
        limit: Option<u32>,
        submit_depth: Option<(RunId, u32)>,
    ) -> Option<u32> {
        let recorded = self.admitted.get(&run).copied();
        let submitted = submit_depth.map(|(_, depth)| depth);
        super::queue_depth::tighter(super::queue_depth::tighter(limit, recorded), submitted)
    }

    fn next_submission(&self, submit_run: Option<RunId>) -> RuntimeResult<Option<(RunId, u32)>> {
        let Some(run) = submit_run else {
            return Ok(None);
        };
        let current = self.submissions.get(&run).copied().unwrap_or(0);
        super::queue_depth::one_more(current, None)
            .map(|count| Some((run, count)))
            .ok_or(crate::RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: u32::MAX,
                limit: u32::MAX,
            })
    }

    fn update(&mut self, update: PendingIndexUpdate) {
        if let Some((run, count)) = update.pending {
            replace_or_insert_live_queue_index(&mut self.pending, run, count);
        }
        if let Some((run, depth)) = update.admitted_depth {
            replace_or_insert_live_queue_index(&mut self.admitted, run, depth);
        }
        if let Some((run, count)) = update.submission {
            replace_or_insert_live_queue_index(&mut self.submissions, run, count);
        }
    }
}

fn reserve_queued_quota(
    reservation: Option<PendingQuotaReservation>,
    ledger: Option<&crate::quota::SharedQuotaLedger>,
) -> RuntimeResult<()> {
    if let Some(reservation) = reservation {
        ledger
            .ok_or(crate::RuntimeError::ResourceAccountingUnderflow {
                resource: "pending_quota_ledger_missing",
            })?
            .reserve(reservation.tenant, reservation.cost_units)?;
    }
    Ok(())
}

#[cfg(test)]
include!("migration/dequeue_count_tests.rs");

fn replace_or_insert_live_queue_index(index: &mut IndexMap<RunId, u32>, run: RunId, value: u32) {
    if let Some(recorded) = index.get_mut(&run) {
        *recorded = value;
    } else {
        let _previous = index.insert(run, value);
    }
}

#[cfg(test)]
include!("migration/enqueue_index_tests.rs");
