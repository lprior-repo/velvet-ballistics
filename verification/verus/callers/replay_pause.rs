const CALLS: [&str; 1] = ["pause::may_store"];

#[path = "crates/vb_storage/src/recovery/complete_scalar/driver/image.rs"]
mod image {
impl<'a> RunReplay<'a> {
    pub fn image(&self) -> Option<ReplayImage> {
        let driver = &self.0;
        let waits_for = driver.waits_for();
        let work = match waits_for {
            Some(WaitsFor::Nothing) => Work::None,
            Some(WaitsFor::RetryTimer { .. }) => Work::RetryTimer,
            Some(_) => Work::Suspended,
            None => Work::HalfDone,
        };
        let over = driver.finished || driver.terminal || driver.expired_ask.is_some();
        let begun = driver.started && driver.attempt.phase == Phase::Open;
        if !pause::may_store(begun, over, work, driver.loose()) {
            return None;
        }
        Some(ReplayImage {
            run: driver.run_id,
            last_seq: driver.previous_seq?,
            run_attempt: driver.attempt.current,
            frame: driver.frame.checkpoint_v1(),
            store: driver.store.checkpoint_v1(),
            collects: driver.collect.snapshots(),
            waits_for: waits_for?,
            settled_retry_fence: driver.settled_retry_fence,
            action_attempts: driver.issued_action_attempts.clone(),
            action_calls: driver.issued_action_calls.clone(),
        })
    }

}

impl Driver<'_> {
    const fn loose(&self) -> Loose {
        Loose {
            outcome_owed: self.owed_outcome.is_some(),
            ticket_chosen: self.retry_ticket.is_some(),
            checkpoint_unproven: self.unproven_checkpoint.is_some(),
            answer_held: self.answer.is_some(),
        }
    }

}

}

