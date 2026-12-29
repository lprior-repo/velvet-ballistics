use super::*;

pub(super) fn check_retired_rejection(
    result: vb_runtime::RuntimeResult<()>,
    runtime: &mut Runtime,
) -> Result<(), String> {
    try_assert_eq!(result, Err(vb_runtime::RuntimeError::RunNotFound))?;
    let status = runtime.shard_status(0).map_err(|e| format!("{e:?}"))?;
    try_assert_eq!(status.command_queue_depth, 0)?;
    try_assert_eq!(runtime.tick_all(), Ok(true))?;
    Ok(())
}

#[test]
fn queued_action_results_lose_to_earlier_retirement_at_tick() -> Result<(), String> {
    for kill in [false, true] {
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(shard_count(1)?, relaxed_config(), journal.clone())
            .map_err(|e| format!("{e:?}"))?;
        let run = RunId::new(20023);
        let workflow =
            action_then_finish_workflow("action_then_finish", 0xA3, ActionId::new(7), None)?;
        try_assert_eq!(submit_action_then_finish(&runtime, run, workflow), Ok(()))?;
        tick_count(&mut runtime, 2)?;
        let ticket = runtime
            .lookup_pending_action_ticket(run, 0)
            .ok_or("missing live ticket")?;
        let retirement = if kill {
            runtime.kill_run(run)
        } else {
            runtime.cancel_run(run)
        };
        try_assert_eq!(retirement, Ok(()))?;
        let failure = ActionFailure {
            code: ActionFailureCode::Rejected,
            retry_policy: RetryPolicy::NonRetryable,
            taint: Taint::Clean,
            detail: None,
            encoded_len: 0,
        };
        try_assert_eq!(runtime.fail_action(ticket, failure), Ok(()))?;
        let output = || ActionOutputReady {
            encoded_len: 2,
            ..action_output(SlotValue::I64(42))
        };
        try_assert_eq!(
            runtime.complete_action_with_output(ticket, output()),
            Ok(())
        )?;
        try_assert_eq!(runtime.tick_all(), Ok(true))?;
        let retired = journal.snapshot().map_err(|e| format!("{e:?}"))?;
        try_assert_eq!(
            runtime.tick_all(),
            Err(vb_runtime::RuntimeError::InvalidActionCompletion)
        )?;
        try_assert_eq!(
            runtime.tick_all(),
            Err(vb_runtime::RuntimeError::RunNotFound)
        )?;
        check_retired_rejection(
            runtime.complete_action_with_output(ticket, output()),
            &mut runtime,
        )?;
        try_assert_eq!(journal.snapshot().map_err(|e| format!("{e:?}"))?, retired)?;
    }
    Ok(())
}
