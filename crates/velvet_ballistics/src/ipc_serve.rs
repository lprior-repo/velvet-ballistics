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

pub(crate) const SERVER_QUEUE_ROWS: u16 = 1024;

pub(crate) fn cmd_ipc_serve(
    socket: &std::path::Path,
    db: &std::path::Path,
    checkpoint: crate::checkpoint_config::CheckpointConfig,
) -> ExitCode {
    let mut reporter = match reporter::IpcReporter::new() {
        Ok(reporter) => reporter,
        Err(error) => {
            errln!("error starting IPC diagnostic reporter: {error}");
            return CliExitCode::IpcError.into();
        }
    };

    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(j) => j,
        Err(e) => {
            reporter.notice(format!("error opening journal at {}: {e}", db.display()));
            return CliExitCode::StorageError.into();
        }
    };
    let journal = Arc::new(journal);
    let queue = match vb_storage::JournalWriterQueue::new(
        usize::from(SERVER_QUEUE_ROWS),
        64,
        vb_storage::StorageLimits::DEFAULT,
    ) {
        Ok(q) => Arc::new(q),
        Err(e) => {
            reporter.notice(format!("error creating journal queue: {e}"));
            return CliExitCode::StorageError.into();
        }
    };
    let runtime_journal = match vb_runtime::journal::RuntimeJournalConfig::new(
        vb_storage::DurabilityProfile::Journaled,
    )
    .shared_journal(Arc::clone(&journal), Arc::clone(&queue))
    {
        Ok(j) => j,
        Err(e) => {
            reporter.notice(format!("error creating runtime journal: {e}"));
            return runtime_exit(&e).into();
        }
    };

    let shard_count = match NonZeroUsize::new(1) {
        Some(count) => count,
        None => NonZeroUsize::MIN,
    };
    let stored = match startup::find_stored_runs(&journal, STARTUP_HEADER_SCAN_LIMIT) {
        Ok(stored) => stored,
        Err(error) => {
            reporter.notice(format!("error reading the stored runs: {error}"));
            return CliExitCode::StorageError.into();
        }
    };
    let config = vb_runtime::shard::ShardConfig {
        policy: stored.policy,
        ..vb_runtime::shard::ShardConfig::default()
    };
    let mut runtime = match vb_runtime::runtime::Runtime::new(shard_count, config, runtime_journal)
    {
        Ok(runtime) => runtime,
        Err(error) => {
            reporter.notice(format!("error creating runtime: {error}"));
            return runtime_exit(&error).into();
        }
    };

    let persistence = IpcJournalService { journal, queue };
    let mut recovered =
        match startup::recover_configured(&persistence, &mut runtime, stored, checkpoint) {
            Ok(report) => report,
            Err(error) => {
                reporter.notice(format!("error recovering startup runs: {error}"));
                return runtime_exit(&error).into();
            }
        };
    for skipped in &recovered.set_aside {
        runtime.set_aside_run(skipped.run, skipped.cause());
    }
    report_startup(&mut recovered, &reporter);
    report_waiting(&recovered.waiting, &reporter);
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&persistence.journal),
        available_names: std::mem::take(&mut recovered.available_names),
    };

    let mut server = match vb_ipc::server::IpcServer::bind(socket) {
        Ok(s) => s,
        Err(e) => {
            reporter.notice(format!(
                "error binding IPC socket at {}: {e}",
                socket.display()
            ));
            return CliExitCode::IpcError.into();
        }
    };
    let terminate = match register_termination_signals() {
        Ok(flag) => flag,
        Err(error) => {
            reporter.notice(format!(
                "error registering IPC termination signals: {error}"
            ));
            return CliExitCode::IpcError.into();
        }
    };

    let mut worker = checkpoint.enabled().then(|| {
        vb_runtime::runtime::CheckpointWorker::new(checkpoint.every_rows(), checkpoint.max_bytes())
    });
    outln!("ipc server listening on {}", socket.display());

    loop {
        if let Some(exit) = shutdown_on_signal(&terminate, &mut runtime, &reporter) {
            return exit;
        }
        let result = persistence.turn_or_drain(&mut server, &mut runtime, &mut resolver, &reporter);
        if let Some(error) = server.take_client_error() {
            reporter.client_error(error);
        }
        if let Some(dropped) = runtime.take_dropped_command() {
            reporter.dropped_command(dropped);
        }
        match result {
            Ok(true) => {
                // Both durable flushes succeeded. Maintenance never decides
                // whether the server can keep serving the journal.
                if let Some(worker) = &mut worker {
                    let before = (worker.oversized(), worker.failures());
                    let _maintenance = worker.turn(&runtime);
                    let after = (worker.oversized(), worker.failures());
                    if let Some(line) = checkpoint_stats::worker_notice(before, after) {
                        reporter.notice(line);
                    }
                }
            }
            Ok(false) => {
                outln!("shutdown requested");
                break;
            }
            Err(e) => {
                reporter.notice(format!("ipc service error: {e}"));
                return e.exit_code().into();
            }
        }
        if let Err(error) =
            persistence.serve_waiting(&mut runtime, &mut resolver, &mut recovered, &reporter)
        {
            drain_after_failure(&mut runtime, &reporter);
            reporter.notice(format!("error recovering a waiting run: {error}"));
            return runtime_exit(&error).into();
        }
    }

    ExitCode::SUCCESS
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

fn report_waiting(waiting: &startup::WaitingRuns, reporter: &IpcReporter) {
    if let Some(first) = waiting.first() {
        reporter.notice(format!(
            "{} stored runs wait for a free place, run {} first",
            waiting.len(),
            first.get()
        ));
    }
}

const TURN_LIMIT: std::time::Duration = std::time::Duration::from_millis(100);

/// The sockets may keep the engine waiting only while it has nothing to do.
fn turn_wait(
    limit: std::time::Duration,
    now: std::time::Instant,
    next_work: Option<std::time::Instant>,
) -> std::time::Duration {
    next_work.map_or(limit, |at| at.saturating_duration_since(now).min(limit))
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

/// What a turn means for the server once its replies are out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterTurn {
    GoOn,
    Stop,
    /// The engine stopped in a drain that failed. Accepted commands may be lost.
    StopUnfinished,
}

const fn after_turn(engine_runs: bool, replies_wait: bool, acknowledged: bool) -> AfterTurn {
    if engine_runs || replies_wait {
        AfterTurn::GoOn
    } else if acknowledged {
        AfterTurn::Stop
    } else {
        AfterTurn::StopUnfinished
    }
}

#[derive(Debug)]
enum IpcServiceError {
    Ipc(vb_ipc::server::IpcServerError),
    Runtime(vb_runtime::RuntimeError),
    Storage(vb_storage::JournalError),
    ShutdownUnfinished,
}

fn runtime_exit(error: &vb_runtime::RuntimeError) -> CliExitCode {
    use vb_runtime::RuntimeError as E;
    match error {
        E::JournalPoisoned
        | E::JournalFull { .. }
        | E::StorageJournalAppend { .. }
        | E::AdmissionHeaderPersistenceFailed { .. }
        | E::UnsupportedOperation {
            operation: "startup_journal_count_overflow" | "startup_journal_not_drained",
        } => CliExitCode::StorageError,
        E::UnsupportedDurabilityProfile { .. }
        | E::UnsupportedAsyncStrictAck
        | E::AdmissionCapabilityDenied { .. } => CliExitCode::ActionPolicyError,
        _ => CliExitCode::RuntimeFailed,
    }
}

impl IpcServiceError {
    fn exit_code(&self) -> CliExitCode {
        match self {
            Self::Ipc(vb_ipc::server::IpcServerError::SubmissionFailed { source })
            | Self::Runtime(source) => runtime_exit(source),
            Self::Ipc(_) => CliExitCode::IpcError,
            Self::Storage(_) => CliExitCode::StorageError,
            Self::ShutdownUnfinished => CliExitCode::RuntimeFailed,
        }
    }
}

impl std::fmt::Display for IpcServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ipc(error) => write!(f, "IPC: {error}"),
            Self::Runtime(error) => write!(f, "runtime: {error}"),
            Self::Storage(error) => write!(f, "storage: {error}"),
            Self::ShutdownUnfinished => {
                f.write_str("the shutdown failed before every accepted command was finished")
            }
        }
    }
}

impl std::error::Error for IpcServiceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Ipc(error) => Some(error),
            Self::Runtime(error) => Some(error),
            Self::Storage(error) => Some(error),
            Self::ShutdownUnfinished => None,
        }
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

pub(crate) fn compiled_record_for_digest(
    journal: &vb_storage::FjallJournal,
    digest: vb_core::WorkflowDigest,
) -> Result<vb_storage::CompiledIrRecord, vb_ipc::server::WorkflowResolutionError> {
    match journal.compiled_ir(digest) {
        Ok(Some(record)) => Ok(record),
        Ok(None) => match journal.compiled_ir_for_source_digest(digest) {
            Ok(Some(record)) => Ok(record),
            Ok(None) => Err(vb_ipc::server::WorkflowResolutionError::NotFound),
            Err(_) => Err(vb_ipc::server::WorkflowResolutionError::InvalidArtifact),
        },
        Err(_) => Err(vb_ipc::server::WorkflowResolutionError::InvalidArtifact),
    }
}

fn decode_compiled_record(
    record: &vb_storage::CompiledIrRecord,
    requested: vb_core::WorkflowDigest,
) -> Result<vb_core::CompiledWorkflow, vb_ipc::server::WorkflowResolutionError> {
    if raw_payload_digest(record) == record.digest {
        return decode_workflow_parts(record.ir.as_slice());
    }

    let artifact = postcard::from_bytes::<vb_storage::AcceptedArtifact>(record.ir.as_slice())
        .map_err(|_| vb_ipc::server::WorkflowResolutionError::InvalidArtifact)?;
    let artifact_digest = vb_storage::admission::accepted_artifact_digest(&artifact)
        .map_err(|_| vb_ipc::server::WorkflowResolutionError::InvalidArtifact)?;
    let digest_matches = artifact.digest == record.digest
        && artifact.verification.digest == record.digest
        && artifact_digest == record.digest;
    let lookup_matches = record.digest == requested || artifact.source_digest == requested;
    if !(digest_matches && lookup_matches) {
        return Err(vb_ipc::server::WorkflowResolutionError::InvalidArtifact);
    }
    decode_workflow_parts(artifact.ir.as_slice())
}

fn raw_payload_digest(record: &vb_storage::CompiledIrRecord) -> vb_core::WorkflowDigest {
    vb_core::WorkflowDigest::from_bytes(blake3::hash(record.ir.as_slice()).into())
}

fn decode_workflow_parts(
    bytes: &[u8],
) -> Result<vb_core::CompiledWorkflow, vb_ipc::server::WorkflowResolutionError> {
    let parts = postcard::from_bytes::<vb_core::WorkflowParts>(bytes)
        .map_err(|_| vb_ipc::server::WorkflowResolutionError::InvalidArtifact)?;
    vb_core::workflow::try_from_parts_detected(parts)
        .map_err(|_| vb_ipc::server::WorkflowResolutionError::InvalidArtifact)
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
