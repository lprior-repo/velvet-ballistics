const CALLS: [&str; 3] = ["queue_depth::tighter", "queue_depth::one_more", "queue_depth::one_less"];

#[path = "crates/vb_runtime/src/shard/types/command_queue_quota.rs"]
mod command_queue_quota {
impl PendingQueueIndexes<'_> {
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

}
}
