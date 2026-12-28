const CALLS: [&str; 2] = ["lifetime_kernel::deadline", "lifetime_kernel::is_over"];

#[path = "crates/vb_core/src/budget/lifetime.rs"]
mod lifetime {
impl RunLifetimeBudget {
    pub fn try_new(
        started_millis: u64,
        max_run_time_seconds: u64,
    ) -> Result<Self, LifetimeBudgetError> {
        match deadline(started_millis, max_run_time_seconds) {
            Deadline::At {
                limit_millis,
                deadline,
            } => Ok(Self {
                started_millis,
                limit_millis,
                deadline_millis: deadline,
            }),
            Deadline::LimitTooLarge => Err(LifetimeBudgetError::LimitOverflow {
                max_run_time_seconds,
            }),
            Deadline::TooLate(limit_millis) => Err(LifetimeBudgetError::DeadlineOverflow {
                started_millis,
                limit_millis,
            }),
        }
    }

    pub const fn is_expired(&self, now_millis: u64) -> bool {
        is_over(now_millis, self.deadline_millis)
    }

}
}
