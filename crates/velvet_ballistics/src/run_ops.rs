use crate::app_impl::prelude::*;
use vb_core::{RunId, RuntimePolicy};
use vb_runtime::{counters::CounterSnapshot, run_checkpoint::RunCheckpointV1, runtime::Runtime};
use vb_storage::{EventSeq, FjallJournal};

mod checkpoint;
mod construction;
mod from_start;
mod history;

struct Retry<'a> {
    run_id: &'a str,
    run: RunId,
    output: OutputFormat,
}

pub(crate) fn cmd_retry(
    run_id: &str,
    requested_step: Option<u16>,
    db: &std::path::Path,
    output: OutputFormat,
    from_start: bool,
) -> ExitCode {
    let run = match parse_run_id(run_id, output) {
        Ok(id) => id,
        Err(code) => return code,
    };
    if let Err(code) = check_journal_dir(db, output) {
        return code;
    }
    if from_start {
        return from_start::cmd_retry_from_start(run, db, output);
    }
    let retry = Retry {
        run_id,
        run,
        output,
    };
    match retry.redrive(db, requested_step) {
        Ok((step, runtime)) => retry.report(step, runtime.counters_snapshot()),
        Err(code) => code,
    }
}

impl Retry<'_> {
    fn redrive(
        &self,
        db: &std::path::Path,
        requested_step: Option<u16>,
    ) -> Result<(u16, Runtime), ExitCode> {
        let journal = FjallJournal::open(db, None).map_err(|error| {
            report_storage_open_error(&error, db, self.output);
            ExitCode::from(CliExitCode::StorageError)
        })?;
        let events = self.history(&journal)?;
        let step = self.failed_step(&events, requested_step)?;
        let checkpoint = self.checkpoint(&events, step)?;
        let policy = history::policy(&events);
        let next = self.next_seq(&events)?;
        let mut runtime = self.runtime(journal, policy, &checkpoint)?;
        runtime
            .recover_retry(self.run, checkpoint, next)
            .map_err(|error| self.runtime_error(format_args!("retry recovery failed: {error}")))?;
        runtime
            .tick_all()
            .map_err(|error| self.runtime_error(format_args!("runtime tick error: {error}")))?;
        Ok((step, runtime))
    }

    fn runtime_error(&self, message: std::fmt::Arguments<'_>) -> ExitCode {
        report_runtime_error(message, self.output);
        CliExitCode::RuntimeFailed.into()
    }

    fn runtime(
        &self,
        journal: FjallJournal,
        policy: RuntimePolicy,
        checkpoint: &RunCheckpointV1,
    ) -> Result<Runtime, ExitCode> {
        let config = vb_runtime::shard::ShardConfig {
            policy,
            ..vb_runtime::shard::ShardConfig::default()
        };
        let journal = Arc::new(journal);
        let mut runtime =
            construction::runtime(NonZeroUsize::MIN, config, &journal, policy, self.output)?;
        crate::run_compiled_runtime::secret_presence::install_stored(
            &mut runtime,
            journal,
            checkpoint.artifact_digest,
        );
        Ok(runtime)
    }

    fn report(&self, step: u16, counters: CounterSnapshot) -> ExitCode {
        let failed = counters.runs_failed;
        let completed = counters.runs_completed;
        if self.output == OutputFormat::Text {
            self.report_text(step, completed, failed);
        } else {
            let payload = serde_json::json!({
                "success": failed == 0,
                "run_id": self.run.get(),
                "requested_step": step,
                "status": if failed != 0 { "failed" } else if completed != 0 { "completed" } else { "accepted" },
                "runtime": { "completed": completed, "failed": failed }
            });
            if failed != 0 {
                json_error(&payload, self.output);
            } else {
                emit_json_or_return!(&payload, self.output);
            }
        }
        if failed != 0 {
            return CliExitCode::RuntimeFailed.into();
        }
        ExitCode::SUCCESS
    }

    fn report_text(&self, step: u16, completed: u64, failed: u64) {
        outln!(
            "run {}: retried step {} completed={} failed={}",
            self.run.get(),
            step,
            completed,
            failed
        );
        if failed != 0 {
            errln!("run failed after retry");
        } else if completed != 0 {
            outln!("run completed");
        } else {
            outln!("run accepted but not terminal after one runtime tick");
        }
    }
}
