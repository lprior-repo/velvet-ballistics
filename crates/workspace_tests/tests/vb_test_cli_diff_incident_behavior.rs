#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, JournalEvent};
use velvet_ballistics::commands_diff::{
    compute_diff, diff_event_summary, event_name, events_differ,
};
use velvet_ballistics::commands_incident::build_incident_report;

fn step_event(run: u64, seq: u64, step: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    }
}

fn step_succeeded(run: u64, seq: u64, step: u16, output: u16) -> JournalEvent {
    JournalEvent::StepSucceeded {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        output: SlotIdx::new(output),
    }
}

fn action_completed(run: u64, seq: u64, step: u16, action: u16) -> JournalEvent {
    JournalEvent::ActionCompletedEvent {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        action: ActionId::new(action),
        attempt: 1,
    }
}

fn action_failed(run: u64, seq: u64, step: u16, action: u16) -> JournalEvent {
    JournalEvent::ActionFailedEvent {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        action: ActionId::new(action),
        attempt: 1,
    }
}

fn slot_written(run: u64, seq: u64, slot: u16, value: Option<&[u8]>) -> JournalEvent {
    JournalEvent::SlotWrittenEvent {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        slot: SlotIdx::new(slot),
        value: value.map(Vec::from),
        extra: None,
        attempt: 1,
    }
}

fn run_finished(run: u64, seq: u64, result: u16) -> JournalEvent {
    JournalEvent::RunFinished {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        result: SlotIdx::new(result),
        attempt: 1,
    }
}

fn run_failed(run: u64, seq: u64) -> JournalEvent {
    JournalEvent::RunFailedEvent {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        attempt: 1,
    }
}

fn run_cancelled(run: u64, seq: u64) -> JournalEvent {
    JournalEvent::RunCancelled {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        attempt: 1,
        reason: None,
    }
}

fn run_accepted(run: u64, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
    }
}

#[test]
fn diff_empty_both_streams() {
    let events_a: &[JournalEvent] = &[];
    let events_b: &[JournalEvent] = &[];
    let result = compute_diff(events_a, events_b);
    assert_eq!(result.events_a, 0);
    assert_eq!(result.events_b, 0);
    assert_eq!(result.diffs, [serde_json::json!({"kind": "missing_run"})]);
}

#[test]
fn diff_identical_streams() {
    let events_a = vec![step_event(1, 1, 1), step_event(1, 2, 2)];
    let events_b = vec![step_event(1, 1, 1), step_event(1, 2, 2)];
    let result = compute_diff(&events_a, &events_b);
    assert_eq!(result.events_a, 2);
    assert_eq!(result.events_b, 2);
    assert!(result.diffs.is_empty());
}

#[test]
fn diff_only_in_a() -> Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![step_event(1, 1, 1)];
    let events_b: &[JournalEvent] = &[];
    let result = compute_diff(&events_a, events_b);
    try_assert_eq!(result.diffs.len(), 1)?;
    let first = result.diffs.first().ok_or("expected diff entry")?;
    try_assert_eq!(first["kind"], "only_in_a")?;
    try_assert_eq!(first["index"], 0)?;
    Ok(())
}

#[test]
fn diff_only_in_b() -> Result<(), Box<dyn std::error::Error>> {
    let events_a: &[JournalEvent] = &[];
    let events_b = vec![step_event(1, 1, 1)];
    let result = compute_diff(events_a, &events_b);
    try_assert_eq!(result.diffs.len(), 1)?;
    let first = result.diffs.first().ok_or("expected diff entry")?;
    try_assert_eq!(first["kind"], "only_in_b")?;
    try_assert_eq!(first["index"], 0)?;
    Ok(())
}

#[test]
fn diff_changed_events() -> Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![step_event(1, 1, 1)];
    let events_b = vec![step_event(1, 1, 2)];
    let result = compute_diff(&events_a, &events_b);
    try_assert_eq!(result.diffs.len(), 1)?;
    let first = result.diffs.first().ok_or("expected diff entry")?;
    try_assert_eq!(first["kind"], "changed")?;
    try_assert_eq!(first["index"], 0)?;
    Ok(())
}

#[test]
fn diff_step_missing_in_b() -> Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![step_succeeded(1, 1, 1, 10)];
    let events_b: &[JournalEvent] = &[];
    let result = compute_diff(&events_a, events_b);
    let diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "step_missing_in_b")
        .ok_or("expected step_missing_in_b diff")?;
    try_assert_eq!(diff["step"], 1)?;
    let outcome_a = diff["outcome_a"]
        .as_str()
        .ok_or("expected outcome_a string")?;
    ensure!(outcome_a.contains("succeeded"))?;
    Ok(())
}

#[test]
fn diff_step_missing_in_a() -> Result<(), Box<dyn std::error::Error>> {
    let events_a: &[JournalEvent] = &[];
    let events_b = vec![step_succeeded(1, 1, 1, 10)];
    let result = compute_diff(events_a, &events_b);
    let diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "step_missing_in_a")
        .ok_or("expected step_missing_in_a diff")?;
    try_assert_eq!(diff["step"], 1)?;
    Ok(())
}

#[test]
fn diff_step_outcome_differs() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![action_failed(1, 1, 1, 5)];
    let events_b = vec![step_succeeded(1, 1, 1, 10)];
    let result = compute_diff(&events_a, &events_b);
    let step_diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "step_outcome_differs");
    ensure!(step_diff.is_some())?;

    Ok(())
}

#[test]
fn diff_slot_missing_in_b() -> Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![slot_written(1, 1, 3, Some(&[0x01, 0x02]))];
    let events_b: &[JournalEvent] = &[];
    let result = compute_diff(&events_a, events_b);
    let diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "slot_missing_in_b")
        .ok_or("expected slot_missing_in_b diff")?;
    try_assert_eq!(diff["slot"], 3)?;
    Ok(())
}

#[test]
fn diff_slot_missing_in_a() -> Result<(), Box<dyn std::error::Error>> {
    let events_a: &[JournalEvent] = &[];
    let events_b = vec![slot_written(1, 1, 3, Some(&[0x01, 0x02]))];
    let result = compute_diff(events_a, &events_b);
    let diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "slot_missing_in_a")
        .ok_or("expected slot_missing_in_a diff")?;
    try_assert_eq!(diff["slot"], 3)?;
    Ok(())
}

#[test]
fn diff_slot_value_differs() -> Result<(), Box<dyn std::error::Error>> {
    let value_a = vb_core::SlotValue::I64(42);
    let value_b = vb_core::SlotValue::I64(99);
    let bytes_a = postcard::to_allocvec(&value_a)?;
    let bytes_b = postcard::to_allocvec(&value_b)?;

    let events_a = vec![slot_written(1, 1, 3, Some(&bytes_a))];
    let events_b = vec![slot_written(1, 1, 3, Some(&bytes_b))];
    let result = compute_diff(&events_a, &events_b);
    let diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "slot_value_differs")
        .ok_or("expected slot_value_differs diff")?;
    try_assert_eq!(diff["slot"], 3)?;
    Ok(())
}

#[test]
fn events_differ_same_events() {
    let a = step_event(1, 1, 1);
    let b = step_event(1, 1, 1);
    assert!(!events_differ(&a, &b));
}

#[test]
fn events_differ_different_step() {
    let a = step_event(1, 1, 1);
    let b = step_event(1, 1, 2);
    assert!(events_differ(&a, &b));
}

#[test]
fn events_differ_different_action() {
    let a = action_completed(1, 1, 1, 10);
    let b = action_completed(1, 1, 1, 20);
    assert!(events_differ(&a, &b));
}

#[test]
fn events_differ_different_output() {
    let a = step_succeeded(1, 1, 1, 10);
    let b = step_succeeded(1, 1, 1, 20);
    assert!(events_differ(&a, &b));
}

#[test]
fn events_differ_different_event_types() {
    let a = step_event(1, 1, 1);
    let b = step_succeeded(1, 1, 1, 10);
    assert!(events_differ(&a, &b));
}

#[test]
fn event_name_correct_for_step_started() {
    let event = step_event(1, 1, 1);
    assert_eq!(event_name(&event), "StepStarted");
}

#[test]
fn event_name_correct_for_step_succeeded() {
    let event = step_succeeded(1, 1, 1, 10);
    assert_eq!(event_name(&event), "StepSucceeded");
}

#[test]
fn event_name_correct_for_action_completed() {
    let event = action_completed(1, 1, 1, 10);
    assert_eq!(event_name(&event), "ActionCompleted");
}

#[test]
fn event_name_correct_for_action_failed() {
    let event = action_failed(1, 1, 1, 10);
    assert_eq!(event_name(&event), "ActionFailed");
}

#[test]
fn event_name_correct_for_run_finished() {
    let event = run_finished(1, 1, 10);
    assert_eq!(event_name(&event), "RunFinished");
}

#[test]
fn event_name_correct_for_run_failed() {
    let event = run_failed(1, 1);
    assert_eq!(event_name(&event), "RunFailed");
}

#[test]
fn diff_event_summary_step_started() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = step_event(1, 5, 3);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "StepStarted"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 5)?;
    try_assert_eq!(*summary.get("step").ok_or("missing summary entry step")?, 3)?;

    Ok(())
}

#[test]
fn diff_event_summary_step_succeeded() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = step_succeeded(1, 5, 3, 7);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "StepSucceeded"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 5)?;
    try_assert_eq!(*summary.get("step").ok_or("missing summary entry step")?, 3)?;
    try_assert_eq!(
        *summary
            .get("output")
            .ok_or("missing summary entry output")?,
        7
    )?;

    Ok(())
}

#[test]
fn diff_event_summary_action_completed() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = action_completed(1, 5, 3, 99);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "ActionCompleted"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 5)?;
    try_assert_eq!(*summary.get("step").ok_or("missing summary entry step")?, 3)?;
    try_assert_eq!(
        *summary
            .get("action")
            .ok_or("missing summary entry action")?,
        99
    )?;

    Ok(())
}

#[test]
fn diff_event_summary_action_failed() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = action_failed(1, 5, 3, 99);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "ActionFailed"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 5)?;
    try_assert_eq!(*summary.get("step").ok_or("missing summary entry step")?, 3)?;
    try_assert_eq!(
        *summary
            .get("action")
            .ok_or("missing summary entry action")?,
        99
    )?;

    Ok(())
}

#[test]
fn diff_event_summary_run_finished() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = run_finished(1, 10, 5);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "RunFinished"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 10)?;
    try_assert_eq!(
        *summary
            .get("result")
            .ok_or("missing summary entry result")?,
        5
    )?;

    Ok(())
}

#[test]
fn diff_event_summary_run_failed() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = run_failed(1, 10);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "RunFailed"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 10)?;

    Ok(())
}

#[test]
fn diff_event_summary_run_accepted() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = run_accepted(1, 1);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "RunAccepted"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 1)?;

    Ok(())
}

#[test]
fn diff_event_summary_slot_written() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = slot_written(1, 5, 3, Some(&[0x01, 0x02]));
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "SlotWritten"
    )?;
    try_assert_eq!(*summary.get("seq").ok_or("missing summary entry seq")?, 5)?;
    try_assert_eq!(*summary.get("slot").ok_or("missing summary entry slot")?, 3)?;
    try_assert_eq!(
        *summary
            .get("has_value")
            .ok_or("missing summary entry has_value")?,
        true
    )?;

    Ok(())
}

#[test]
fn diff_event_summary_slot_written_none() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let event = slot_written(1, 5, 3, None);
    let summary = diff_event_summary(&event);
    try_assert_eq!(
        *summary.get("type").ok_or("missing summary entry type")?,
        "SlotWritten"
    )?;
    try_assert_eq!(*summary.get("slot").ok_or("missing summary entry slot")?, 3)?;
    try_assert_eq!(
        *summary
            .get("has_value")
            .ok_or("missing summary entry has_value")?,
        false
    )?;

    Ok(())
}

#[test]
fn incident_empty_events() {
    let report = build_incident_report("run-1", &[]);
    assert!(!report.failure_found);
    assert_eq!(report.failure_code, "");
    assert!(report.failed_at_step.is_none());
    assert!(report.side_effects.is_empty());
    assert!(report.repair_hints.is_empty());
}

#[test]
fn incident_run_failed_event() {
    let events = vec![step_event(1, 1, 1), run_failed(1, 10)];
    let report = build_incident_report("run-1", &events);
    assert!(report.failure_found);
    assert_eq!(report.failure_code, "RunFailed");
    assert_eq!(report.failed_at_step, Some(1));
}

#[test]
fn incident_run_cancelled() {
    let events = vec![
        step_event(1, 1, 1),
        step_event(1, 2, 2),
        run_cancelled(1, 10),
    ];
    let report = build_incident_report("run-1", &events);
    assert!(report.failure_found);
    assert_eq!(report.failure_code, "RunCancelled");
    assert_eq!(report.failed_at_step, Some(2));
}

#[test]
fn incident_action_completed_side_effects() -> Result<(), Box<dyn std::error::Error>> {
    let events = vec![action_completed(1, 2, 1, 100)];
    let report = build_incident_report("run-1", &events);
    ensure!(!report.failure_found)?;
    try_assert_eq!(report.side_effects.len(), 1)?;
    let first = report
        .side_effects
        .first()
        .ok_or("expected side effect entry")?;
    try_assert_eq!(first["step"], 1)?;
    try_assert_eq!(first["action"], 100)?;
    try_assert_eq!(first["certainty"], "confirmed")?;
    Ok(())
}

#[test]
fn incident_action_failed_side_effects() -> Result<(), Box<dyn std::error::Error>> {
    let events = vec![action_failed(1, 2, 2, 200)];
    let report = build_incident_report("run-1", &events);
    ensure!(!report.failure_found)?;
    try_assert_eq!(report.side_effects.len(), 1)?;
    let first = report
        .side_effects
        .first()
        .ok_or("expected side effect entry")?;
    try_assert_eq!(first["certainty"], "failed")?;
    Ok(())
}

#[test]
fn incident_multiple_events_with_failure() {
    let events = vec![
        step_event(1, 1, 1),
        action_completed(1, 2, 1, 10),
        action_failed(1, 3, 1, 20),
        step_event(1, 4, 2),
        action_completed(1, 5, 2, 30),
        run_failed(1, 10),
    ];
    let report = build_incident_report("run-1", &events);
    assert!(report.failure_found);
    assert_eq!(report.failure_code, "RunFailed");
    assert_eq!(report.failed_at_step, Some(2));
    assert_eq!(report.side_effects.len(), 3);
    assert!(!report.repair_hints.is_empty());
}

#[test]
fn incident_multiple_step_started_tracking() {
    let events = vec![
        step_event(1, 1, 1),
        step_event(1, 2, 3),
        step_event(1, 3, 5),
        step_event(1, 4, 7),
        run_failed(1, 10),
    ];
    let report = build_incident_report("run-1", &events);
    assert!(report.failure_found);
    assert_eq!(report.failed_at_step, Some(7));
}

#[test]
fn incident_run_failed_repair_hints() {
    let events = vec![
        step_event(1, 1, 1),
        action_completed(1, 2, 1, 10),
        step_event(1, 3, 2),
        action_failed(1, 4, 2, 20),
        step_event(1, 5, 3),
        action_completed(1, 6, 3, 30),
        run_failed(1, 10),
    ];
    let report = build_incident_report("run-1", &events);
    assert!(report.failure_found);
    assert_eq!(report.failure_code, "RunFailed");
    assert_eq!(report.failed_at_step, Some(3));
    assert_eq!(report.side_effects.len(), 3);
    assert!(!report.repair_hints.is_empty());
}

#[test]
fn incident_run_cancelled_repair_hints() -> Result<(), Box<dyn std::error::Error>> {
    let events = vec![
        step_event(1, 1, 1),
        action_completed(1, 2, 1, 10),
        run_cancelled(1, 10),
    ];
    let report = build_incident_report("run-1", &events);
    ensure!(report.failure_found)?;
    try_assert_eq!(report.failure_code, "RunCancelled")?;
    ensure!(!report.repair_hints.is_empty())?;
    let first_hint = report
        .repair_hints
        .first()
        .and_then(|v| v.as_str())
        .ok_or("expected first repair hint string")?;
    ensure!(first_hint.contains("cancelled"))?;
    Ok(())
}

#[test]
fn incident_report_run_id() {
    let events = vec![run_failed(1, 10)];
    let report = build_incident_report("my-run-42", &events);
    assert_eq!(report.run_id, "my-run-42");
}

#[test]
fn incident_no_side_effects() {
    let events = vec![step_event(1, 1, 1), step_event(1, 2, 2)];
    let report = build_incident_report("run-1", &events);
    assert!(!report.failure_found);
    assert!(report.side_effects.is_empty());
}

#[test]
fn incident_side_effects_no_failure() {
    let events = vec![
        action_completed(1, 1, 1, 10),
        action_completed(1, 2, 1, 20),
        step_event(1, 3, 2),
    ];
    let report = build_incident_report("run-1", &events);
    assert!(!report.failure_found);
    assert_eq!(report.side_effects.len(), 2);
}

#[test]
fn diff_mixed_only_and_changed() -> Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![step_event(1, 1, 1), step_event(1, 2, 2)];
    let events_b = vec![step_event(1, 1, 1), step_event(1, 2, 3)];
    let result = compute_diff(&events_a, &events_b);
    try_assert_eq!(result.diffs.len(), 1)?;
    let first = result.diffs.first().ok_or("expected diff entry")?;
    try_assert_eq!(first["kind"], "changed")?;
    Ok(())
}

#[test]
fn diff_action_failed_vs_step_succeeded() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![step_succeeded(1, 1, 1, 10)];
    let events_b = vec![action_failed(1, 1, 1, 5)];
    let result = compute_diff(&events_a, &events_b);
    let outcome_diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "step_outcome_differs");
    ensure!(outcome_diff.is_some())?;

    Ok(())
}

#[test]
fn diff_slot_none_vs_some() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let events_a = vec![slot_written(1, 1, 1, None)];
    let events_b = vec![slot_written(1, 1, 1, Some(&[0x01]))];
    let result = compute_diff(&events_a, &events_b);
    let slot_diff = result
        .diffs
        .iter()
        .find(|d| d["kind"] == "slot_value_differs");
    ensure!(slot_diff.is_some())?;

    Ok(())
}

#[test]
fn incident_run_failed_no_prior_step() {
    let events = vec![run_failed(1, 10)];
    let report = build_incident_report("run-1", &events);
    assert!(report.failure_found);
    assert_eq!(report.failure_code, "RunFailed");
    assert!(report.failed_at_step.is_none());
}

#[test]
fn incident_run_cancelled_no_prior_step() {
    let events = vec![run_cancelled(1, 10)];
    let report = build_incident_report("run-1", &events);
    assert!(report.failure_found);
    assert_eq!(report.failure_code, "RunCancelled");
    assert!(report.failed_at_step.is_none());
}
