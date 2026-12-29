use crate::app_impl::prelude::*;
use crate::run_compiled_runtime::completion_output::{completion_json, completion_text};
use vb_runtime::counters::CounterSnapshot;
use vb_runtime::runtime::completion_observation::CompletionObservation;

pub(super) struct Outcome {
    counters: CounterSnapshot,
    completion: Option<CompletionObservation>,
    success: bool,
    status: &'static str,
}

impl Outcome {
    pub(super) fn new(
        counters: CounterSnapshot,
        completion: Option<CompletionObservation>,
        completed: bool,
    ) -> Self {
        let success = completed && completion.is_some();
        let status = if counters.runs_failed != 0 {
            "failed"
        } else if completed {
            "completed"
        } else {
            "waiting"
        };
        Self {
            counters,
            completion,
            success,
            status,
        }
    }

    fn json(&self, run_id: &str) -> serde_json::Value {
        let counters = &self.counters;
        serde_json::json!({
            "success": self.success,
            "run_id": run_id,
            "status": self.status,
            "runtime": {
                "submitted": counters.runs_submitted,
                "completed": counters.runs_completed,
                "failed": counters.runs_failed,
                "steps": counters.steps_executed
            },
            "completion": completion_json(self.completion)
        })
    }

    fn text(&self, run_id: &str) {
        let counters = &self.counters;
        outln!(
            "run {run_id}: submitted={} completed={} failed={} steps={}",
            counters.runs_submitted,
            counters.runs_completed,
            counters.runs_failed,
            counters.steps_executed
        );
        if let Some(line) = completion_text(self.completion) {
            outln!("{line}");
        }
        if self.success {
            outln!("run completed");
        } else {
            outln!("run {}; no successful completion observed", self.status);
        }
    }

    pub(super) fn emit(self, run_id: &str, output: OutputFormat) -> ExitCode {
        if output != OutputFormat::Text {
            emit_json_or_return!(&self.json(run_id), output);
        } else {
            self.text(run_id);
        }
        if self.success {
            ExitCode::SUCCESS
        } else {
            CliExitCode::RuntimeFailed.into()
        }
    }
}
