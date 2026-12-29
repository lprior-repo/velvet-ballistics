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

#[cfg(test)]
#[path = "event_render_tests.rs"]
mod rendering;

pub(crate) fn print_event(event: &JournalEvent) {
    outln!("{}", event_line(event));
}

// Never render a nested record with Debug: it can contain a whole checkpoint,
// an operator's free text or credentials for completing an action.
fn event_line(event: &JournalEvent) -> String {
    use JournalEvent::*;
    let seq = event.seq().get();
    let run = event.run_id().get();
    let step_line =
        |name: &str, step: vb_core::StepIdx| format!("  seq={seq}: {name} step={}", step.get());
    let action_line = |name: &str, step: vb_core::StepIdx, action: vb_core::ActionId| {
        format!(
            "  seq={seq}: {name} step={} action={}",
            step.get(),
            action.get()
        )
    };
    match event {
        RunAccepted { .. } => format!("  seq={seq}: RunAccepted"),
        RunAdmission { policy, .. } => format!("  seq={seq}: RunAdmission policy={policy:?}"),
        StepStarted { step, .. } => step_line("StepStarted", *step),
        StepSucceeded { step, output, .. } => format!(
            "  seq={seq}: StepSucceeded step={} output={}",
            step.get(),
            output.get()
        ),
        StepFailed { step, .. } => step_line("StepFailed", *step),
        ActionScheduled { step, action, .. } => action_line("ActionScheduled", *step, *action),
        ActionCompletedEvent { step, action, .. } => action_line("ActionCompleted", *step, *action),
        ActionFailedEvent { step, action, .. } => action_line("ActionFailed", *step, *action),
        SlotWrittenEvent { slot, .. } => format!("  seq={seq}: SlotWritten slot={}", slot.get()),
        SuspensionDeadlineEvent {
            step,
            deadline_unix_ms,
            ..
        } => format!(
            "  seq={seq}: SuspensionDeadline step={} deadline_unix_ms={deadline_unix_ms}",
            step.get()
        ),
        WaitScheduledEvent { step, .. } => step_line("WaitScheduled", *step),
        AskScheduledEvent { step, .. } => step_line("AskScheduled", *step),
        AskAnsweredEvent { step, .. } => step_line("AskAnswered", *step),
        AskTimedOutEvent { step, .. } => step_line("AskTimedOut", *step),
        RetryScheduledEvent { step, .. } => step_line("RetryScheduled", *step),
        RunCancelled { .. } => format!("  seq={seq}: RunCancelled"),
        RunFinished { result, .. } => format!("  seq={seq}: RunFinished result={}", result.get()),
        RunFailedEvent { .. } => format!("  seq={seq}: RunFailed"),
        RunResumed { .. } => format!("  seq={seq}: RunResumed run={run}"),
        RunRetried { .. } => format!("  seq={seq}: RunRetried run={run}"),
        RunAnswered { slot_idx, .. } => {
            format!("  seq={seq}: RunAnswered run={run} slot={}", slot_idx.get())
        }
        RetryTimerScheduled { step, attempt, .. } => format!(
            "  seq={seq} RetryTimerScheduled run={run} step={} attempt={attempt} timer=[REDACTED]",
            step.get()
        ),
        RetryCheckpoint {
            step,
            attempt,
            payload_digest,
            ..
        } => format!(
            "  seq={seq} RetryCheckpoint run={run} step={} attempt={attempt} payload_digest={payload_digest:?}",
            step.get()
        ),
        ActionScheduledTicket {
            ticket,
            input,
            output,
            action_abi_digest,
            ..
        } => format!(
            "  seq={seq} ActionScheduledTicket run={run} ticket={} input={} output={} abi={action_abi_digest:?}",
            ticket_summary(ticket),
            input.get(),
            output.get()
        ),
        ActionCompletedEnvelope {
            ticket,
            output,
            outcome,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
            ..
        } => format!(
            "  seq={seq} ActionCompletedEnvelope run={run} ticket={} output={} outcome={outcome:?} len={encoded_len} taint={taint:?} digest={value_digest:?} abi={action_abi_digest:?}",
            ticket_summary(ticket),
            output.get()
        ),
        ActionAbandoned { ticket, .. } => format!(
            "  seq={seq} ActionAbandoned run={run} ticket={}",
            ticket_summary(ticket)
        ),
        PolicyDecisionEvent { decision, .. } => format!(
            "  seq={seq} PolicyDecision run={run} decision={:?}",
            decision.outcome
        ),
        GateDecisionEvent { record, .. } => format!(
            "  seq={seq} GateDecision run={run} gate={} outcome={:?}",
            record.gate.get(),
            record.outcome
        ),
        CompatibilityDecisionEvent { .. } => {
            format!("  seq={seq}: CompatibilityDecisionEvent run={run}")
        }
        RunAdmissionBudget { .. } => format!("  seq={seq}: RunAdmissionBudget run={run}"),
        GateOpenedEvent {
            gate, opened_at_ms, ..
        } => format!(
            "  seq={seq} GateOpened run={run} gate={} opened_at_ms={opened_at_ms}",
            gate.id.get()
        ),
        TenantAdmissionEvent {
            tenant, cost_units, ..
        } => format!(
            "  seq={seq} TenantAdmission run={run} tenant={tenant:?} cost_units={cost_units}"
        ),
        GateOpenedBoundEvent {
            gate, opened_at_ms, ..
        } => format!(
            "  seq={seq} GateOpenedBound run={run} gate={} opened_at_ms={opened_at_ms}",
            gate.gate.id.get()
        ),
        GateDecisionBoundEvent { record, .. } => format!(
            "  seq={seq} GateDecisionBound run={run} gate={} outcome={:?}",
            record.record.gate.get(),
            record.record.outcome
        ),
        RunBudgetOriginEvent { .. } => format!("  seq={seq}: RunBudgetOriginEvent run={run}"),
        WaitResolvedEvent { step, attempt, .. } => format!(
            "  seq={seq} WaitResolved run={run} step={} attempt={attempt}",
            step.get()
        ),
        RunKilled { attempt, .. } => format!("  seq={seq} RunKilled run={run} attempt={attempt}"),
        RunContinuation { .. } => {
            format!("  seq={seq}: RunContinuation run={run} carrier=[REDACTED]")
        }
    }
}

pub(crate) fn ticket_summary(ticket: &vb_core::ActionTicket) -> String {
    format!(
        "step={} action={} attempt={}",
        ticket.step.get(),
        ticket.action.get(),
        ticket.attempt
    )
}
