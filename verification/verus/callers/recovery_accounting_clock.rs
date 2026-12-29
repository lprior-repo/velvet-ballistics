const CALLS: [&str; 2] = ["recovery_accounting_clock::resolve", "recovery_accounting_clock::terminal"];

#[path = "crates/vb_runtime/src/recovery/accounting.rs"]
mod accounting {
pub(crate) fn validate_terminal_budget_origin(
    admission: &crate::admission::RunAdmission,
    origin: Option<u64>,
) -> RuntimeResult<()> {
    if let Some((started, budget)) = recovery_accounting_clock::terminal(origin, admission.budget())
    {
        let _lifetime = recovery_lifetime(started, &budget)?;
    }
    Ok(())
}
}

#[path = "crates/vb_runtime/src/recovery/accounting/origin.rs"]
mod origin {
pub(crate) fn resolve_run_started_millis(
    admission: Option<&crate::admission::RunAdmission>,
    recovered: Option<u64>,
) -> RuntimeResult<Option<u64>> {
    let budgeted = admission.is_some_and(|admission| admission.budget().is_some());
    recovery_accounting_clock::resolve(recovered, budgeted).map_err(|()| {
        RuntimeError::RecoveryCannotResume {
            reason: String::from("budget_origin_missing"),
        }
    })
}
}
