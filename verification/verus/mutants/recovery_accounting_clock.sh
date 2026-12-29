# Run against the isolated copy after the mutation gate defines both helpers.
kernel_mutant recovery_accounting_clock vb_runtime/src/recovery/accounting/recovery_accounting_clock.rs \
    '(None, true) => Err(())' '(None, true) => Ok(None)' 'accept a missing live budget origin'
kernel_mutant recovery_accounting_clock vb_runtime/src/recovery/accounting/recovery_accounting_clock.rs \
    '=> Some((started, limit))' '=> Some((0, limit))' 'reset terminal start to the epoch'
caller_mutant vb_runtime/src/recovery/accounting/origin.rs \
    'recovery_accounting_clock::resolve(recovered, budgeted)' 'recovery_accounting_clock::resolve(recovered, !budgeted)' resolve_run_started_millis 'invert the live budget requirement'
caller_mutant vb_runtime/src/recovery/accounting.rs \
    'recovery_accounting_clock::terminal(origin, admission.budget())' 'recovery_accounting_clock::terminal(None, admission.budget())' validate_terminal_budget_origin 'skip terminal deadline validation'
