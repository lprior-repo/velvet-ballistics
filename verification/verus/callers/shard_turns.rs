const CALLS: [&str; 2] = ["turn::next_class", "turn::passed_after"];

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/tick_drive.rs"]
mod tick_drive {
impl Shard {
    fn tick_inner(&mut self) -> RuntimeResult<bool> {
        self.command_queue.require_unfenced()?;
        if self.control.shutting_down {
            return Ok(false);
        }

        self.expire_overdue_run_lifetime()?;

        let due = self.due_timer();
        let waiting = Waiting {
            command: !self.command_queue.is_empty(),
            timer: due.is_some(),
            run: self.next_pending_run().is_some(),
        };
        let class = next_class(self.control.passed, waiting, PATIENCE);
        self.control.passed = passed_after(self.control.passed, waiting, class);
        match class {
            Some(WorkClass::Command) => self.serve_command(),
            Some(WorkClass::Timer) => self.serve_due_timer().map(|()| true),
            Some(WorkClass::Run) => self.drive_one_pending_run().map(|()| true),
            None => Ok(true),
        }
    }

    fn due_timer(&self) -> Option<crate::shard::timer_wheel::TimerEntry> {
        self.run_aggregate
            .pending_timer_due_peek(crate::shard::helpers::timer::monotonic_now())
    }

}
}
