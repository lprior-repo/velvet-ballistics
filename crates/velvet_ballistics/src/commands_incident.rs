#![forbid(unsafe_code)]
#![allow(unreachable_pub)]

use vb_storage::events::JournalEvent;
use vb_storage::journal::incident::{
    SideEffectCertainty, analyze_incident_events, build_repair_hints,
};

pub struct IncidentReport {
    pub run_id: String,
    pub failure_code: String,
    pub failure_found: bool,
    pub failed_at_step: Option<u16>,
    pub side_effects: Vec<serde_json::Value>,
    pub repair_hints: Vec<serde_json::Value>,
}

pub fn build_incident_report(run_id: &str, events: &[JournalEvent]) -> IncidentReport {
    let analysis = analyze_incident_events(events);
    let hints = build_repair_hints(
        &analysis.failure_code,
        &analysis.side_effects,
        analysis.failed_at_step,
    );

    IncidentReport {
        run_id: run_id.to_string(),
        failure_code: analysis.failure_code,
        failure_found: analysis.failure_found,
        failed_at_step: analysis.failed_at_step,
        side_effects: analysis
            .side_effects
            .into_iter()
            .map(|se| {
                serde_json::json!({
                    "step": se.step,
                    "action": se.action,
                    "certainty": match se.certainty {
                        SideEffectCertainty::Confirmed => "confirmed",
                        SideEffectCertainty::Failed => "failed",
                        SideEffectCertainty::Unknown => "unknown",
                    }
                })
            })
            .collect(),
        repair_hints: hints.into_iter().map(serde_json::Value::String).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vb_core::{ActionId, RunId, StepIdx};
    use vb_storage::{EventSeq, JournalEvent};

    fn step_event(step: u16) -> JournalEvent {
        JournalEvent::StepStarted {
            run: RunId::new(1),
            seq: EventSeq::new(1),
            step: StepIdx::new(step),
            attempt: 1,
        }
    }

    fn action_completed(step: u16, action: u16) -> JournalEvent {
        JournalEvent::ActionCompletedEvent {
            run: RunId::new(1),
            seq: EventSeq::new(2),
            step: StepIdx::new(step),
            action: ActionId::new(action),
            attempt: 1,
        }
    }

    fn action_failed(step: u16, action: u16) -> JournalEvent {
        JournalEvent::ActionFailedEvent {
            run: RunId::new(1),
            seq: EventSeq::new(2),
            step: StepIdx::new(step),
            action: ActionId::new(action),
            attempt: 1,
        }
    }

    fn run_failed() -> JournalEvent {
        JournalEvent::RunFailedEvent {
            run: RunId::new(1),
            seq: EventSeq::new(10),
            attempt: 1,
        }
    }

    fn run_cancelled() -> JournalEvent {
        JournalEvent::RunCancelled {
            run: RunId::new(1),
            seq: EventSeq::new(10),
            attempt: 1,
            reason: None,
        }
    }

    #[test]
    fn t_001_empty_events() {
        let report = build_incident_report("run-1", &[]);
        assert!(!report.failure_found);
        assert_eq!(report.failure_code, "");
        assert!(report.failed_at_step.is_none());
        assert!(report.side_effects.is_empty());
    }

    #[test]
    fn t_002_run_failed_event() {
        let events = vec![step_event(1), run_failed()];
        let report = build_incident_report("run-1", &events);
        assert!(report.failure_found);
        assert_eq!(report.failure_code, "RunFailed");
        assert_eq!(report.failed_at_step, Some(1));
    }

    #[test]
    fn t_003_run_cancelled() {
        let events = vec![step_event(1), step_event(2), run_cancelled()];
        let report = build_incident_report("run-1", &events);
        assert!(report.failure_found);
        assert_eq!(report.failure_code, "RunCancelled");
        assert_eq!(report.failed_at_step, Some(2));
    }

    #[test]
    fn t_004_action_completed_side_effects() -> Result<(), Box<dyn std::error::Error>> {
        let events = vec![action_completed(1, 100)];
        let report = build_incident_report("run-1", &events);
        check_condition!(!report.failure_found);
        check_assert_eq!(report.side_effects.len(), 1);
        let effect = report.side_effects.first().ok_or("missing side effect")?;
        check_assert_eq!(*effect.get("step").ok_or("missing step")?, 1);
        check_assert_eq!(*effect.get("action").ok_or("missing action")?, 100);
        check_assert_eq!(
            *effect.get("certainty").ok_or("missing certainty")?,
            "confirmed"
        );
        Ok(())
    }

    #[test]
    fn t_005_action_failed_side_effects() -> Result<(), Box<dyn std::error::Error>> {
        let events = vec![action_failed(2, 200)];
        let report = build_incident_report("run-1", &events);
        check_condition!(!report.failure_found);
        check_assert_eq!(report.side_effects.len(), 1);
        check_assert_eq!(
            *report
                .side_effects
                .first()
                .ok_or("missing side effect")?
                .get("certainty")
                .ok_or("missing certainty")?,
            "failed"
        );
        Ok(())
    }

    #[test]
    fn t_006_multiple_events() {
        let events = vec![
            step_event(1),
            action_completed(1, 10),
            action_failed(1, 20),
            step_event(2),
            action_completed(2, 30),
            run_failed(),
        ];
        let report = build_incident_report("run-1", &events);
        assert!(report.failure_found);
        assert_eq!(report.failure_code, "RunFailed");
        assert_eq!(report.failed_at_step, Some(2));
        assert_eq!(report.side_effects.len(), 3);
    }

    #[test]
    fn t_007_multiple_step_started_tracking() {
        let events = vec![
            step_event(1),
            step_event(3),
            step_event(5),
            step_event(7),
            run_failed(),
        ];
        let report = build_incident_report("run-1", &events);
        assert!(report.failure_found);
        assert_eq!(report.failed_at_step, Some(7));
    }

    #[test]
    fn t_008_mixed_events_full_report() {
        let events = vec![
            step_event(1),
            action_completed(1, 10),
            step_event(2),
            action_failed(2, 20),
            step_event(3),
            action_completed(3, 30),
            run_failed(),
        ];
        let report = build_incident_report("run-1", &events);
        assert!(report.failure_found);
        assert_eq!(report.failure_code, "RunFailed");
        assert_eq!(report.failed_at_step, Some(3));
        assert_eq!(report.side_effects.len(), 3);
        assert!(!report.repair_hints.is_empty());
    }

    #[test]
    fn t_014_completed_run_not_incident() {
        let events = vec![
            step_event(1),
            action_completed(1, 10),
            step_event(2),
            action_completed(2, 20),
            JournalEvent::RunFinished {
                run: RunId::new(1),
                seq: EventSeq::new(10),
                result: vb_core::SlotIdx::ZERO,
                attempt: 1,
            },
        ];
        let report = build_incident_report("run-1", &events);
        assert!(!report.failure_found);
        assert_eq!(report.failure_code, "");
    }

    #[test]
    fn t_015_cancelled_run_incident() {
        let events = vec![step_event(1), run_cancelled()];
        let report = build_incident_report("run-1", &events);
        assert!(report.failure_found);
        assert_eq!(report.failure_code, "RunCancelled");
    }
}
