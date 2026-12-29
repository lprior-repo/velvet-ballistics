const CALLS: [&str; 2] = ["checkpoint_due::due", "checkpoint_due::end"];

#[path = "crates/vb_runtime/src/runtime/checkpoint_worker.rs"]
mod checkpoint_worker {
    impl CheckpointWorker {
        fn begin(&mut self, runtime: &Runtime, target: Target) -> RuntimeResult<CheckpointTurn> {
            let last = self.attempted.get(&target.run).copied().unwrap_or_default();
            if !checkpoint_due::due(target.rows, last, self.every, true) {
                return Ok(CheckpointTurn::Idle);
            }
            let db = runtime.recovery_storage_journal()?;
            // The shard cursor includes queued rows. Never infer durability from it.
            let end = EventSeq::new(target.rows.saturating_sub(1));
            if db.get_event_bytes(target.run, end)?.is_none() {
                return Ok(CheckpointTurn::Idle);
            }
            db.persist_strict()?;
            self.remember(target);
            let job = Job::start(runtime, db, target, last, self.every)?;
            let count = job.next;
            self.job = Some(Box::new(job));
            Ok(CheckpointTurn::Replayed(count))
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
