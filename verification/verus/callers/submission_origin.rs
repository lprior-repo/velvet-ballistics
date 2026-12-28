const CALLS: [&str; 1] = ["submission_origin::has_started"];

#[path = "crates/vb_storage/src/inputs/submission.rs"]
mod submission {
fn validate_submission_origin(submission: &RunSubmission) -> Result<(), JournalError> {
    let Some(origin) = submission.budget_origin_millis else {
        return Ok(());
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| JournalError::ClockUnavailable)?;
    let now = u64::try_from(now.as_millis()).map_err(|_| JournalError::InvalidConfig {
        field: "run_budget_origin",
        reason: "clock_overflow",
    })?;
    if !submission_origin::has_started(origin, now) {
        return Err(JournalError::InvalidConfig {
            field: "run_budget_origin",
            reason: "future",
        });
    }
    Ok(())
}
}
