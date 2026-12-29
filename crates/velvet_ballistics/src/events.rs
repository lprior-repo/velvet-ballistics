use crate::app_impl::prelude::*;
use crate::inspect::write_vb_kyyf_trace;
use crate::replay::{event_to_json, write_locked_read_surface};
use vb_core::workflow::LifecycleState;
use vb_storage::JournalEvent;

pub(crate) fn cmd_events(
    run_id: &str,
    db: &std::path::Path,
    output: OutputFormat,
    status: Option<EventStatus>,
    limit: Option<i64>,
) -> ExitCode {
    let rid = match parse_run_id(run_id, output) {
        Ok(id) => id,
        Err(code) => return code,
    };

    if let Err(code) = check_journal_dir(db, output) {
        return code;
    }

    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(j) => j,
        Err(vb_storage::JournalError::ProcessLockHeld { .. }) => {
            return write_locked_read_surface("events", run_id, output);
        }
        Err(error) => {
            report_storage_open_error(&error, db, output);
            return CliExitCode::StorageError.into();
        }
    };

    match read_events(&journal, rid) {
        Ok(Some(events)) => {
            let limit = limit
                .and_then(|value| usize::try_from(value).ok())
                .unwrap_or(usize::MAX);
            let selected = events
                .iter()
                .filter(|event| status.is_none_or(|status| event_status(event) == status.as_str()))
                .take(limit);
            emit_events(run_id, output, selected)
        }
        Ok(None) => {
            if output == OutputFormat::Text {
                errln!("run {run_id}: no events found");
            } else {
                json_error(
                    &serde_json::json!({
                        "success": false,
                        "run_id": run_id,
                        "status": "not_found",
                        "events": [],
                        "total": 0,
                        "error": format!("run {run_id}: no events found")
                    }),
                    output,
                );
            }
            CliExitCode::ValidationFailed.into()
        }
        Err(error) => {
            let message = format!("error reading events for run {run_id}: {error}");
            if output == OutputFormat::Text {
                errln!("{message}");
            } else {
                json_error(
                    &serde_json::json!({"success": false, "error": message}),
                    output,
                );
            }
            CliExitCode::StorageError.into()
        }
    }
}

fn read_events(
    journal: &vb_storage::FjallJournal,
    run: vb_core::RunId,
) -> vb_storage::trimming::TrimResult<Option<Vec<JournalEvent>>> {
    let events = journal.events_for_run(run)?;
    let known = !events.is_empty()
        || journal.run_header(run)?.is_some()
        || journal.latest_durable_snapshot_seq(run)?.is_some();
    Ok(known.then_some(events))
}

// Use run lifecycle for journal rows, with admission pending and Ask timeouts failed.
fn event_status(event: &JournalEvent) -> &'static str {
    let state = match event {
        JournalEvent::RunAccepted { .. }
        | JournalEvent::RunAdmission { .. }
        | JournalEvent::RunAdmissionBudget { .. }
        | JournalEvent::TenantAdmissionEvent { .. }
        | JournalEvent::CompatibilityDecisionEvent { .. }
        | JournalEvent::RunBudgetOriginEvent { .. } => LifecycleState::Pending,
        JournalEvent::AskTimedOutEvent { .. } => LifecycleState::Failed,
        _ => vb_storage::journal::incident::event_to_lifecycle(event),
    };
    match state {
        LifecycleState::Pending => "pending",
        LifecycleState::Active => "active",
        LifecycleState::WaitingAnswer => "waiting_answer",
        LifecycleState::Cancelled => "cancelled",
        LifecycleState::Completed => "completed",
        LifecycleState::Failed => "failed",
        _ => "active",
    }
}

fn emit_events<'a>(
    run_id: &str,
    output: OutputFormat,
    events: impl Iterator<Item = &'a JournalEvent>,
) -> ExitCode {
    match output {
        OutputFormat::Text => {
            let count = events.inspect(|event| print_event(event)).count();
            outln!("{count} event(s) total");
            write_vb_kyyf_trace("events", run_id, count);
        }
        OutputFormat::Yaml | OutputFormat::Postcard => {
            let events: Vec<_> = events.map(event_to_json).collect();
            let total = events.len();
            emit_json_or_return!(
                &serde_json::json!({
                    "schema_version": cli_envelope::SCHEMA_VERSION,
                    "kind": "events_report",
                    "run_id": run_id,
                    "events": events,
                    "total": total
                }),
                output,
            );
        }
    }
    ExitCode::SUCCESS
}

pub(crate) fn print_event(event: &vb_storage::JournalEvent) {
    match event {
        vb_storage::JournalEvent::RunAccepted { seq, .. } => {
            outln!("  seq={}: RunAccepted", seq.get());
        }
        vb_storage::JournalEvent::RunAdmission { seq, policy, .. } => {
            outln!("  seq={}: RunAdmission policy={policy:?}", seq.get());
        }
        vb_storage::JournalEvent::StepStarted { seq, step, .. } => {
            outln!("  seq={}: StepStarted step={}", seq.get(), step.get());
        }
        vb_storage::JournalEvent::StepSucceeded {
            seq, step, output, ..
        } => {
            outln!(
                "  seq={}: StepSucceeded step={} output={}",
                seq.get(),
                step.get(),
                output.get()
            );
        }
        vb_storage::JournalEvent::StepFailed { seq, step, .. } => {
            outln!("  seq={}: StepFailed step={}", seq.get(), step.get());
        }
        vb_storage::JournalEvent::ActionScheduled {
            seq, step, action, ..
        } => {
            outln!(
                "  seq={}: ActionScheduled step={} action={}",
                seq.get(),
                step.get(),
                action.get()
            );
        }
        vb_storage::JournalEvent::ActionCompletedEvent {
            seq, step, action, ..
        } => {
            outln!(
                "  seq={}: ActionCompleted step={} action={}",
                seq.get(),
                step.get(),
                action.get()
            );
        }
        vb_storage::JournalEvent::ActionFailedEvent {
            seq, step, action, ..
        } => {
            outln!(
                "  seq={}: ActionFailed step={} action={}",
                seq.get(),
                step.get(),
                action.get()
            );
        }
        vb_storage::JournalEvent::SlotWrittenEvent { seq, slot, .. } => {
            outln!("  seq={}: SlotWritten slot={}", seq.get(), slot.get());
        }
        vb_storage::JournalEvent::SuspensionDeadlineEvent {
            seq,
            step,
            deadline_unix_ms,
            ..
        } => {
            outln!(
                "  seq={}: SuspensionDeadline step={} deadline_unix_ms={deadline_unix_ms}",
                seq.get(),
                step.get()
            );
        }
        vb_storage::JournalEvent::WaitScheduledEvent { seq, step, .. } => {
            outln!("  seq={}: WaitScheduled step={}", seq.get(), step.get());
        }
        vb_storage::JournalEvent::AskScheduledEvent { seq, step, .. } => {
            outln!("  seq={}: AskScheduled step={}", seq.get(), step.get());
        }
        vb_storage::JournalEvent::AskAnsweredEvent { seq, step, .. } => {
            outln!("  seq={}: AskAnswered step={}", seq.get(), step.get());
        }
        vb_storage::JournalEvent::AskTimedOutEvent { seq, step, .. } => {
            outln!("  seq={}: AskTimedOut step={}", seq.get(), step.get());
        }
        vb_storage::JournalEvent::RetryScheduledEvent { seq, step, .. } => {
            outln!("  seq={}: RetryScheduled step={}", seq.get(), step.get());
        }
        vb_storage::JournalEvent::RunCancelled { seq, .. } => {
            outln!("  seq={}: RunCancelled", seq.get());
        }
        vb_storage::JournalEvent::RunFinished { seq, result, .. } => {
            outln!("  seq={}: RunFinished result={}", seq.get(), result.get());
        }
        vb_storage::JournalEvent::RunFailedEvent { seq, .. } => {
            outln!("  seq={}: RunFailed", seq.get());
        }
        vb_storage::JournalEvent::RunResumed { seq, run, .. } => {
            outln!("  seq={}: RunResumed run={}", seq.get(), run.get());
        }
        vb_storage::JournalEvent::RunRetried { seq, run, .. } => {
            outln!("  seq={}: RunRetried run={}", seq.get(), run.get());
        }
        vb_storage::JournalEvent::RunAnswered {
            seq, run, slot_idx, ..
        } => {
            outln!(
                "  seq={}: RunAnswered run={} slot={}",
                seq.get(),
                run.get(),
                slot_idx.get()
            );
        }
        vb_storage::JournalEvent::RetryTimerScheduled {
            seq,
            run,
            step,
            attempt,
            timer,
        } => outln!(
            "  seq={} RetryTimerScheduled run={} step={} attempt={} timer={timer:?}",
            seq.get(),
            run.get(),
            step.get(),
            attempt
        ),
        vb_storage::JournalEvent::RetryCheckpoint {
            seq,
            run,
            step,
            attempt,
            payload_digest,
            ..
        } => outln!(
            "  seq={} RetryCheckpoint run={} step={} attempt={} payload_digest={payload_digest:?}",
            seq.get(),
            run.get(),
            step.get(),
            attempt
        ),
        vb_storage::JournalEvent::ActionScheduledTicket {
            seq,
            run,
            ticket,
            input,
            output,
            action_abi_digest,
        } => outln!(
            "  seq={} ActionScheduledTicket run={} ticket={ticket:?} input={} output={} abi={action_abi_digest:?}",
            seq.get(),
            run.get(),
            input.get(),
            output.get()
        ),
        vb_storage::JournalEvent::ActionCompletedEnvelope {
            seq,
            run,
            ticket,
            output,
            outcome,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
            ..
        } => outln!(
            "  seq={} ActionCompletedEnvelope run={} ticket={ticket:?} output={} outcome={outcome:?} len={} taint={taint:?} digest={value_digest:?} abi={action_abi_digest:?}",
            seq.get(),
            run.get(),
            output.get(),
            encoded_len
        ),
        vb_storage::JournalEvent::ActionAbandoned { seq, run, ticket } => outln!(
            "  seq={} ActionAbandoned run={} ticket={ticket:?}",
            seq.get(),
            run.get()
        ),
        vb_storage::JournalEvent::PolicyDecisionEvent { seq, run, decision } => outln!(
            "  seq={} PolicyDecision run={} decision={decision:?}",
            seq.get(),
            run.get()
        ),
        vb_storage::JournalEvent::GateDecisionEvent { seq, run, record } => outln!(
            "  seq={} GateDecision run={} record={record:?}",
            seq.get(),
            run.get()
        ),
        vb_storage::JournalEvent::CompatibilityDecisionEvent { seq, run, decision } => outln!(
            "  seq={} CompatibilityDecision run={} decision={decision:?}",
            seq.get(),
            run.get()
        ),
        vb_storage::JournalEvent::RunAdmissionBudget {
            seq,
            run,
            artifact_digest,
            budget,
            ..
        } => outln!(
            "  seq={} RunAdmissionBudget run={} artifact={artifact_digest:?} budget={budget:?}",
            seq.get(),
            run.get()
        ),
        vb_storage::JournalEvent::GateOpenedEvent {
            seq,
            run,
            gate,
            opened_at_ms,
            requester,
        } => outln!(
            "  seq={} GateOpened run={} gate={gate:?} opened_at_ms={} requester={requester:?}",
            seq.get(),
            run.get(),
            opened_at_ms
        ),
        vb_storage::JournalEvent::TenantAdmissionEvent {
            seq,
            run,
            tenant,
            cost_units,
        } => outln!(
            "  seq={} TenantAdmission run={} tenant={tenant:?} cost_units={}",
            seq.get(),
            run.get(),
            cost_units
        ),
        vb_storage::JournalEvent::GateOpenedBoundEvent {
            seq,
            run,
            gate,
            opened_at_ms,
            requester,
        } => outln!(
            "  seq={} GateOpenedBound run={} gate={gate:?} opened_at_ms={} requester={requester:?}",
            seq.get(),
            run.get(),
            opened_at_ms
        ),
        vb_storage::JournalEvent::GateDecisionBoundEvent { seq, run, record } => outln!(
            "  seq={} GateDecisionBound run={} record={record:?}",
            seq.get(),
            run.get()
        ),
        vb_storage::JournalEvent::RunBudgetOriginEvent {
            seq,
            run,
            started_millis,
        } => outln!(
            "  seq={} RunBudgetOrigin run={} started_millis={}",
            seq.get(),
            run.get(),
            started_millis
        ),
        vb_storage::JournalEvent::WaitResolvedEvent {
            seq,
            run,
            step,
            attempt,
        } => outln!(
            "  seq={} WaitResolved run={} step={} attempt={}",
            seq.get(),
            run.get(),
            step.get(),
            attempt
        ),
        vb_storage::JournalEvent::RunKilled { seq, run, attempt } => outln!(
            "  seq={} RunKilled run={} attempt={}",
            seq.get(),
            run.get(),
            attempt
        ),
        vb_storage::JournalEvent::RunContinuation { carrier } => {
            outln!("  RunContinuation carrier={carrier:?}")
        }
    }
}
