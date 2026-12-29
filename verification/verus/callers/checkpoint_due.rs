const CALLS: [&str; 2] = ["checkpoint_due::due", "checkpoint_due::end"];

#[path = "crates/vb_runtime/src/runtime/checkpoint_worker.rs"]
mod checkpoint_worker {
    impl CheckpointWorker {
        fn step(&mut self, runtime: &Runtime) -> RuntimeResult<CheckpointTurn> {
            if let Some(mut job) = self.job.take() {
                if !job.live(runtime) {
                    return Ok(CheckpointTurn::Discarded);
                }
                if job.next == job.target.rows {
                    let outcome = job.write(self.cap)?;
                    if outcome == CheckpointTurn::Stored
                        && let Some(image) = job.pause.as_ref()
                        && let Some(progress) = self.progress.get_mut(&job.target.run)
                    {
                        progress.published(image.covers().last.get().saturating_add(1));
                    } else if outcome == CheckpointTurn::TooLarge
                        && let Some(progress) = self.progress.get_mut(&job.target.run)
                    {
                        progress.oversized(job.target.rows);
                    }
                    return Ok(outcome);
                }
                let rows = job.advance()?;
                self.job = Some(job);
                return Ok(CheckpointTurn::Replayed(rows));
            }
            let Some(target) = self.pick(runtime) else {
                return Ok(CheckpointTurn::Idle);
            };
            self.begin(runtime, target)
        }
        fn begin(&mut self, runtime: &Runtime, target: Target) -> RuntimeResult<CheckpointTurn> {
            let mut progress = self.progress.get(&target.run).copied().unwrap_or_default();
            if !progress.ready(target.rows, self.every) {
                return Ok(CheckpointTurn::Idle);
            }
            let db = runtime.recovery_storage_journal()?;
            // The shard cursor includes queued rows. Never infer durability from it.
            let end = EventSeq::new(target.rows.saturating_sub(1));
            if db.get_event_bytes(target.run, end)?.is_none() {
                return Ok(CheckpointTurn::Idle);
            }
            // Back off only this exact prefix on failure or a mid-step ending.
            progress.started(target.rows);
            self.remember(target.run, progress);
            db.persist_strict()?;
            let job = Job::start(runtime, db, target, progress.interval_base(), self.every)?;
            let count = job.next;
            self.job = Some(Box::new(job));
            Ok(CheckpointTurn::Replayed(count))
        }
        fn remember(&mut self, run: RunId, progress: Progress) {
            // A forgotten entry only costs a later replay. Refresh in FIFO order.
            let _old = self.progress.shift_remove(&run);
            if self.progress.len() >= 4096 {
                let _evicted = self.progress.shift_remove_index(0);
            }
            let _old = self.progress.insert(run, progress);
        }
    }
    impl Job {
        fn start(
            runtime: &Runtime,
            db: Arc<FjallJournal>,
            target: Target,
            last: u64,
            every: u64,
        ) -> RuntimeResult<Self> {
            // Only the admission prefix is needed to load the immutable plan.
            let mut head = Vec::new();
            for index in 0..target.rows.min(8) {
                head.push(row(&db, target.run, index)?);
            }
            let known = runtime.run_knowledge(target.run, &read(HeadRows::default(), &head))?;
            let mut job = Self {
                db,
                target,
                last,
                every,
                next: 0,
                replay: Replay::new(known, |facts| RecoveryFold::new(facts)),
                pause: None,
            };
            for event in head {
                job.push(&event)?;
            }
            job.through(checkpoint_due::end(0, target.rows))?;
            Ok(job)
        }
        fn live(&self, runtime: &Runtime) -> bool {
            let target = self.target;
            runtime
                .recovery_storage_journal()
                .is_ok_and(|db| Arc::ptr_eq(&self.db, &db))
                && runtime.shard_for_run(target.run).is_ok_and(|shard| {
                    shard
                        .run_state_get(target.run)
                        .is_some_and(|state| state.run_attempt.get() == target.attempt)
                        && shard.journal_sequence_for(target.run).get() >= target.rows
                })
        }
        fn advance(&mut self) -> RuntimeResult<u64> {
            let start = self.next;
            self.through(checkpoint_due::end(start, self.target.rows))?;
            Ok(self.next.saturating_sub(start))
        }
        fn push(&mut self, event: &JournalEvent) -> RuntimeResult<()> {
            let rows = self.next.saturating_add(1);
            let eligible = checkpoint_due::due(rows, self.last, self.every, true);
            let image = self.replay.with_dependent_mut(|_, fold| {
                fold.push(event);
                fold.checkpoint_pause(eligible)
            })?;
            if checkpoint_due::due(rows, self.last, self.every, image.is_some()) {
                self.pause = image;
            }
            self.next = rows;
            Ok(())
        }
        fn write(&self, cap: usize) -> RuntimeResult<CheckpointTurn> {
            let Some(image) = self.pause.as_ref() else {
                return Ok(CheckpointTurn::Discarded);
            };
            let bytes = match image.store() {
                Ok(bytes) if bytes.len() <= cap => bytes,
                Ok(_) | Err(ImageRefusal::TooLarge) => return Ok(CheckpointTurn::TooLarge),
                Err(_) => return Err(RuntimeError::EncodeFailed),
            };
            self.db
                .put_checkpoint(self.target.run, image.covers().last, &bytes)?;
            Ok(CheckpointTurn::Stored)
        }
    }
}
#[path = "crates/vb_runtime/src/runtime/checkpoint_worker/progress.rs"]
mod progress {
    fn high_water(left: u64, right: u64) -> u64 {
        if left > right { left } else { right }
    }
    impl Progress {
        fn interval_base(self) -> u64 {
            high_water(self.saved, self.too_large)
        }
        fn oversized(&mut self, rows: u64) {
            self.too_large = high_water(self.too_large, rows);
        }
        fn ready(self, rows: u64, every: u64) -> bool {
            rows > self.attempted && checkpoint_due::due(rows, self.interval_base(), every, true)
        }
        fn started(&mut self, rows: u64) {
            self.attempted = high_water(self.attempted, rows);
        }
        fn published(&mut self, rows: u64) {
            self.saved = high_water(self.saved, rows);
        }
    }
}
