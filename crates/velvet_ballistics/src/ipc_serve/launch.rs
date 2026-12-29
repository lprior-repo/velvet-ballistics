use super::*;
use crate::checkpoint_config::CheckpointConfig;
use std::path::Path;
use vb_ipc::server::IpcServer;
use vb_runtime::runtime::{CheckpointWorker, Runtime};

fn open_service(db: &Path, reporter: &IpcReporter) -> Result<IpcJournalService, CliExitCode> {
    let journal = vb_storage::FjallJournal::open(db, None).map_err(|e| {
        reporter.notice(format!("error opening journal at {}: {e}", db.display()));
        CliExitCode::StorageError
    })?;
    let queue = vb_storage::JournalWriterQueue::new(
        usize::from(SERVER_QUEUE_ROWS),
        64,
        vb_storage::StorageLimits::DEFAULT,
    )
    .map_err(|e| {
        reporter.notice(format!("error creating journal queue: {e}"));
        CliExitCode::StorageError
    })?;
    Ok(IpcJournalService {
        journal: Arc::new(journal),
        queue: Arc::new(queue),
    })
}

fn shared_journal(
    service: &IpcJournalService,
    reporter: &IpcReporter,
) -> Result<vb_runtime::journal::SharedRuntimeJournal, CliExitCode> {
    vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
        .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))
        .map_err(|e| {
            reporter.notice(format!("error creating runtime journal: {e}"));
            runtime_exit(&e)
        })
}

fn create_runtime(
    service: &IpcJournalService,
    reporter: &IpcReporter,
) -> Result<(Runtime, startup::StoredRuns), CliExitCode> {
    let runtime_journal = shared_journal(service, reporter)?;
    let stored = startup::find_stored_runs(&service.journal, STARTUP_HEADER_SCAN_LIMIT).map_err(
        |error| {
            reporter.notice(format!("error reading the stored runs: {error}"));
            CliExitCode::StorageError
        },
    )?;
    let config = vb_runtime::shard::ShardConfig {
        policy: stored.policy,
        ..vb_runtime::shard::ShardConfig::default()
    };
    let runtime = Runtime::new(NonZeroUsize::MIN, config, runtime_journal).map_err(|error| {
        reporter.notice(format!("error creating runtime: {error}"));
        runtime_exit(&error)
    })?;
    Ok((runtime, stored))
}

fn recover(
    service: &IpcJournalService,
    runtime: &mut Runtime,
    stored: startup::StoredRuns,
    checkpoint: CheckpointConfig,
    reporter: &IpcReporter,
) -> Result<(startup::StartupReport, StorageWorkflowResolver), CliExitCode> {
    let mut recovered =
        startup::recover_configured(service, runtime, stored, checkpoint).map_err(|error| {
            reporter.notice(format!("error recovering startup runs: {error}"));
            runtime_exit(&error)
        })?;
    for skipped in &recovered.set_aside {
        runtime.set_aside_run(skipped.run, skipped.cause());
    }
    report_startup(&mut recovered, reporter);
    report_waiting(&recovered.waiting, reporter);
    let resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: std::mem::take(&mut recovered.available_names),
    };
    Ok((recovered, resolver))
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

fn listen(
    socket: &Path,
    reporter: &IpcReporter,
) -> Result<(IpcServer, Arc<std::sync::atomic::AtomicBool>), CliExitCode> {
    let server = IpcServer::bind(socket).map_err(|e| {
        reporter.notice(format!(
            "error binding IPC socket at {}: {e}",
            socket.display()
        ));
        CliExitCode::IpcError
    })?;
    let terminate = register_termination_signals().map_err(|error| {
        reporter.notice(format!(
            "error registering IPC termination signals: {error}"
        ));
        CliExitCode::IpcError
    })?;
    Ok((server, terminate))
}

fn maintain(worker: &mut Option<CheckpointWorker>, runtime: &Runtime, reporter: &IpcReporter) {
    // Both durable flushes succeeded. Maintenance never decides
    // whether the server can keep serving the journal.
    if let Some(worker) = worker {
        let before = (worker.oversized(), worker.failures());
        let _maintenance = worker.turn(runtime);
        let after = (worker.oversized(), worker.failures());
        if let Some(line) = checkpoint_stats::worker_notice(before, after) {
            reporter.notice(line);
        }
    }
}

struct Session {
    resolver: StorageWorkflowResolver,
    recovered: startup::StartupReport,
    service: IpcJournalService,
    runtime: Runtime,
}

impl Session {
    fn open(
        db: &Path,
        checkpoint: CheckpointConfig,
        reporter: &IpcReporter,
    ) -> Result<Self, CliExitCode> {
        let service = open_service(db, reporter)?;
        let (mut runtime, stored) = create_runtime(&service, reporter)?;
        let (recovered, resolver) = recover(&service, &mut runtime, stored, checkpoint, reporter)?;
        Ok(Self {
            resolver,
            recovered,
            service,
            runtime,
        })
    }

    fn poll(
        &mut self,
        server: &mut IpcServer,
        reporter: &mut IpcReporter,
    ) -> Result<bool, CliExitCode> {
        let result =
            self.service
                .turn_or_drain(server, &mut self.runtime, &mut self.resolver, reporter);
        if let Some(error) = server.take_client_error() {
            reporter.client_error(error);
        }
        if let Some(dropped) = self.runtime.take_dropped_command() {
            reporter.dropped_command(dropped);
        }
        result.map_err(|e| {
            reporter.notice(format!("ipc service error: {e}"));
            e.exit_code()
        })
    }

    fn resume_waiting(&mut self, reporter: &IpcReporter) -> Result<(), CliExitCode> {
        self.service
            .serve_waiting(
                &mut self.runtime,
                &mut self.resolver,
                &mut self.recovered,
                reporter,
            )
            .map_err(|error| {
                drain_after_failure(&mut self.runtime, reporter);
                reporter.notice(format!("error recovering a waiting run: {error}"));
                runtime_exit(&error)
            })
    }
}

pub(super) fn serve(
    socket: &Path,
    db: &Path,
    checkpoint: CheckpointConfig,
    mut reporter: IpcReporter,
) -> Result<ExitCode, CliExitCode> {
    let mut session = Session::open(db, checkpoint, &reporter)?;
    let (mut server, terminate) = listen(socket, &reporter)?;
    let mut worker = checkpoint
        .enabled()
        .then(|| CheckpointWorker::new(checkpoint.every_rows(), checkpoint.max_bytes()));
    outln!("ipc server listening on {}", socket.display());

    loop {
        if let Some(exit) = shutdown_on_signal(&terminate, &mut session.runtime, &reporter) {
            return Ok(exit);
        }
        if !session.poll(&mut server, &mut reporter)? {
            outln!("shutdown requested");
            return Ok(ExitCode::SUCCESS);
        }
        maintain(&mut worker, &session.runtime, &reporter);
        session.resume_waiting(&reporter)?;
    }
}

#[cfg(test)]
mod tests;
