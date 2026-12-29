use crate::app_impl::prelude::*;
use vb_core::policy::RuntimePolicy;
#[path = "ipc_serve/checkpoint_stats.rs"]
mod checkpoint_stats;
#[path = "ipc_serve/checkpoints.rs"]
mod checkpoints;
#[path = "ipc_serve/reporter.rs"]
mod reporter;
use reporter::IpcReporter;
#[path = "ipc_serve/startup.rs"]
mod startup;
#[cfg(test)]
use startup::recover_startup;

mod artifact;
mod error;
mod launch;
mod turn_policy;

pub(crate) use artifact::compiled_record_for_digest;
use artifact::decode_compiled_record;
use error::{IpcServiceError, runtime_exit};
use turn_policy::{AfterTurn, TURN_LIMIT, after_turn, turn_wait};

pub(crate) const SERVER_QUEUE_ROWS: u16 = 1024;

pub(crate) fn cmd_ipc_serve(
    socket: &std::path::Path,
    db: &std::path::Path,
    checkpoint: crate::checkpoint_config::CheckpointConfig,
) -> ExitCode {
    let reporter = match reporter::IpcReporter::new() {
        Ok(reporter) => reporter,
        Err(error) => {
            errln!("error starting IPC diagnostic reporter: {error}");
            return CliExitCode::IpcError.into();
        }
    };
    launch::serve(socket, db, checkpoint, reporter).unwrap_or_else(ExitCode::from)
}

fn register_termination_signals() -> Result<Arc<std::sync::atomic::AtomicBool>, std::io::Error> {
    let terminate = Arc::new(std::sync::atomic::AtomicBool::new(false));
    signal_hook::flag::register(signal_hook::consts::SIGINT, Arc::clone(&terminate))?;
    signal_hook::flag::register(signal_hook::consts::SIGTERM, Arc::clone(&terminate))?;
    Ok(terminate)
}

fn shutdown_on_signal(
    terminate: &std::sync::atomic::AtomicBool,
    runtime: &mut vb_runtime::runtime::Runtime,
    reporter: &IpcReporter,
) -> Option<ExitCode> {
    terminate
        .load(std::sync::atomic::Ordering::Relaxed)
        .then(|| finish_signal_shutdown(runtime, reporter))
}

// Tests observe the real result, never substitute a shutdown implementation.
#[cfg(test)]
thread_local! {
    static DRAIN_OBSERVATIONS: std::cell::RefCell<Vec<Result<usize, vb_runtime::RuntimeError>>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn drain_service(
    runtime: &mut vb_runtime::runtime::Runtime,
) -> Result<vb_runtime::runtime::ShutdownReport, vb_runtime::runtime::ShutdownFailure> {
    let result = runtime.shutdown_graceful();
    #[cfg(test)]
    DRAIN_OBSERVATIONS.with_borrow_mut(|calls| {
        calls.push(
            result
                .as_ref()
                .map(|report| report.commands_drained())
                .map_err(|failure| failure.cause().clone()),
        )
    });
    result
}

/// A fatal service error still wins, even if the remaining accepted work drains.
/// Never resume polling, retry indefinitely, or send a successful shutdown reply.
fn drain_after_failure(runtime: &mut vb_runtime::runtime::Runtime, reporter: &IpcReporter) {
    if let Err(error) = drain_service(runtime) {
        reporter.notice(format!(
            "IPC shutdown after service failure also failed: {error}"
        ));
    }
}

fn finish_signal_shutdown(
    runtime: &mut vb_runtime::runtime::Runtime,
    reporter: &IpcReporter,
) -> ExitCode {
    match drain_service(runtime) {
        Ok(report) => {
            outln!(
                "shutdown completed after signal ({} commands drained)",
                report.commands_drained()
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            reporter.notice(format!("IPC shutdown after signal failed: {error}"));
            runtime_exit(error.cause()).into()
        }
    }
}

/// Prints what became of stored runs since the last call.
fn report_startup(report: &mut startup::StartupReport, reporter: &IpcReporter) {
    for line in report.checkpoints.take_lines() {
        reporter.notice(line);
    }
    let (expired, set_aside) = report.take_news();
    for run in expired {
        reporter.notice(format!(
            "run {} passed its lifetime while the server was down and was failed",
            run.get()
        ));
    }
    for skipped in set_aside {
        reporter.notice(format!(
            "run {} was not resumed and stays as it is in the journal: {}",
            skipped.run.get(),
            skipped.cause()
        ));
    }
}

struct IpcJournalService {
    journal: Arc<vb_storage::FjallJournal>,
    queue: Arc<vb_storage::JournalWriterQueue>,
}

impl IpcJournalService {
    /// Only the outer serving loop owns fatal shutdown. A single turn remains
    /// observable independently, including the work pending at its failure.
    fn turn_or_drain(
        &self,
        server: &mut vb_ipc::server::IpcServer,
        runtime: &mut vb_runtime::runtime::Runtime,
        resolver: &mut StorageWorkflowResolver,
        reporter: &IpcReporter,
    ) -> Result<bool, IpcServiceError> {
        self.turn(server, runtime, resolver, Some(TURN_LIMIT))
            .inspect_err(|_| drain_after_failure(runtime, reporter))
    }

    fn turn(
        &self,
        server: &mut vb_ipc::server::IpcServer,
        runtime: &mut vb_runtime::runtime::Runtime,
        resolver: &mut StorageWorkflowResolver,
        timeout: Option<std::time::Duration>,
    ) -> Result<bool, IpcServiceError> {
        self.flush_batch()?;
        let now = std::time::Instant::now();
        let limit = timeout.unwrap_or(TURN_LIMIT);
        let wait = turn_wait(limit, now, runtime.next_work(now));
        if !server
            .poll_once_with_resolver(runtime, Some(wait), Some(resolver))
            .map_err(IpcServiceError::Ipc)?
        {
            return Ok(false);
        }
        let alive = runtime.tick_all().map_err(IpcServiceError::Runtime)?;
        self.flush_turn_journal()?;
        match after_turn(
            alive,
            server.has_pending_responses(),
            server.shutdown_acknowledged(),
        ) {
            AfterTurn::GoOn => Ok(true),
            AfterTurn::Stop => Ok(false),
            AfterTurn::StopUnfinished => Err(IpcServiceError::ShutdownUnfinished),
        }
    }

    // A tick may enqueue far more than a single batch. Each nonempty flush
    // retires at least one row, even when atomic groups shorten the batch.
    // Never return to the socket writer with an uncommitted tail.
    fn flush_turn_journal(&self) -> Result<(), IpcServiceError> {
        for _ in 0..=SERVER_QUEUE_ROWS {
            if self.flush_batch()? == 0 {
                return Ok(());
            }
        }
        Err(IpcServiceError::Storage(
            vb_storage::JournalError::QueueFull,
        ))
    }

    fn flush_batch(&self) -> Result<usize, IpcServiceError> {
        self.queue
            .flush_batch_durable(&self.journal)
            .map(|report| report.drained)
            .map_err(IpcServiceError::Storage)
    }
}

#[cfg(test)]
#[path = "ipc_serve_tests.rs"]
mod tests;

struct StorageWorkflowResolver {
    journal: Arc<vb_storage::FjallJournal>,
    available_names: crate::run_compiled_runtime::secret_presence::AvailableNames,
}

impl vb_ipc::server::WorkflowResolver for StorageWorkflowResolver {
    fn prepare_runtime(
        &mut self,
        runtime: &mut vb_runtime::runtime::Runtime,
        workflow: &vb_core::CompiledWorkflow,
    ) {
        self.available_names.install(runtime, workflow);
    }

    fn resolve_workflow(
        &mut self,
        digest: vb_core::WorkflowDigest,
    ) -> Result<vb_core::CompiledWorkflow, vb_ipc::server::WorkflowResolutionError> {
        let record = compiled_record_for_digest(&self.journal, digest)?;
        decode_compiled_record(&record, digest)
    }
}

/// The most rows that one stored run may have to be resumed: the bound of the replay
/// that loads them, less the rows that end a run.
const STARTUP_HEADER_SCAN_LIMIT: usize = 65_532;

impl IpcJournalService {
    fn serve_waiting(
        &self,
        runtime: &mut vb_runtime::runtime::Runtime,
        resolver: &mut StorageWorkflowResolver,
        report: &mut startup::StartupReport,
        reporter: &IpcReporter,
    ) -> Result<(), vb_runtime::RuntimeError> {
        startup::Recovery {
            service: self,
            runtime,
            names: &mut resolver.available_names,
        }
        .recover_waiting(report)?;
        for skipped in &report.set_aside {
            runtime.set_aside_run(skipped.run, skipped.cause());
        }
        report_startup(report, reporter);
        Ok(())
    }

    fn flush_startup_journal(&self) -> Result<(), vb_runtime::RuntimeError> {
        let counts = self.queue.pending_profile_counts()?;
        let pending = counts.journaled.checked_add(counts.strict).ok_or(
            vb_runtime::RuntimeError::UnsupportedOperation {
                operation: "startup_journal_count_overflow",
            },
        )?;
        for _ in 0..pending {
            if self.queue.flush_batch_durable(&self.journal)?.drained == 0 {
                break;
            }
        }
        let counts = self.queue.pending_profile_counts()?;
        if counts.journaled != 0 || counts.strict != 0 {
            return Err(vb_runtime::RuntimeError::UnsupportedOperation {
                operation: "startup_journal_not_drained",
            });
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "ipc_startup_recovery_tests.rs"]
mod startup_recovery_tests;

#[cfg(test)]
#[path = "ipc_restart_tests.rs"]
mod ipc_restart_tests;
