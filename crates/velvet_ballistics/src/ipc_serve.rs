use crate::app_impl::prelude::*;
#[path = "ipc_serve/startup.rs"]
mod startup;
use startup::recover_startup;

pub(crate) fn cmd_ipc_serve(socket: &std::path::Path, db: &std::path::Path) -> ExitCode {
    let journal = match vb_storage::FjallJournal::open(db, None) {
        Ok(j) => j,
        Err(e) => {
            errln!("error opening journal at {}: {e}", db.display());
            return CliExitCode::IpcError.into();
        }
    };
    let journal = Arc::new(journal);
    let queue =
        match vb_storage::JournalWriterQueue::new(1024, 64, vb_storage::StorageLimits::DEFAULT) {
            Ok(q) => Arc::new(q),
            Err(e) => {
                errln!("error creating journal queue: {e}");
                return CliExitCode::IpcError.into();
            }
        };
    let runtime_journal = match vb_runtime::journal::RuntimeJournalConfig::new(
        vb_storage::DurabilityProfile::Journaled,
    )
    .shared_journal(Arc::clone(&journal), Arc::clone(&queue))
    {
        Ok(j) => j,
        Err(e) => {
            errln!("error creating runtime journal: {e}");
            return CliExitCode::IpcError.into();
        }
    };

    let shard_count = match NonZeroUsize::new(1) {
        Some(count) => count,
        None => NonZeroUsize::MIN,
    };
    let admission_policy = match detect_admission_policy(&journal) {
        Ok(policy) => policy,
        Err(error) => {
            errln!("error deriving runtime durability policy: {error}");
            return CliExitCode::IpcError.into();
        }
    };
    let config = vb_runtime::shard::ShardConfig {
        policy: admission_policy,
        ..vb_runtime::shard::ShardConfig::default()
    };
    let mut runtime = match vb_runtime::runtime::Runtime::new(shard_count, config, runtime_journal)
    {
        Ok(runtime) => runtime,
        Err(error) => {
            errln!("error creating runtime: {error}");
            return CliExitCode::IpcError.into();
        }
    };

    let persistence = IpcJournalService { journal, queue };
    let available_names =
        match recover_startup(&persistence, &mut runtime, STARTUP_HEADER_SCAN_LIMIT) {
            Ok(report) => {
                report_startup(&report);
                report.available_names
            }
            Err(error) => {
                errln!("error recovering startup runs: {error}");
                return CliExitCode::IpcError.into();
            }
        };
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&persistence.journal),
        available_names,
    };

    let mut server = match vb_ipc::server::IpcServer::bind(socket) {
        Ok(s) => s,
        Err(e) => {
            errln!("error binding IPC socket at {}: {e}", socket.display());
            return CliExitCode::IpcError.into();
        }
    };

    outln!("ipc server listening on {}", socket.display());

    loop {
        let result = persistence.turn(&mut server, &mut runtime, &mut resolver, Some(TURN_LIMIT));
        if let Some(error) = server.take_client_error() {
            errln!("ipc peer error: {error}");
        }
        if let Some(dropped) = runtime.take_dropped_command() {
            errln!(
                "run {}: an accepted command was dropped: {} ({} since start)",
                dropped.run.get(),
                dropped.reason,
                dropped.total
            );
        }
        match result {
            Ok(true) => {}
            Ok(false) => {
                outln!("shutdown requested");
                break;
            }
            Err(e) => {
                errln!("ipc service error: {e}");
                return CliExitCode::IpcError.into();
            }
        }
    }

    ExitCode::SUCCESS
}

fn report_startup(report: &startup::StartupReport) {
    for run in &report.expired {
        errln!(
            "run {} passed its lifetime while the server was down and was failed",
            run.get()
        );
    }
    for skipped in &report.set_aside {
        errln!(
            "run {} was not resumed and stays as it is in the journal: {}",
            skipped.run.get(),
            skipped.reason
        );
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
        self.flush_batch()?;
        Ok(alive || server.has_pending_responses())
    }

    fn flush_batch(&self) -> Result<(), IpcServiceError> {
        self.queue
            .flush_batch_durable(&self.journal)
            .map_err(IpcServiceError::Storage)?;
        Ok(())
    }
}

#[derive(Debug)]
enum IpcServiceError {
    Ipc(vb_ipc::server::IpcServerError),
    Runtime(vb_runtime::RuntimeError),
    Storage(vb_storage::JournalError),
    MixedPolicies {
        first: vb_core::policy::RuntimePolicy,
        conflicting: vb_core::policy::RuntimePolicy,
    },
}

impl std::fmt::Display for IpcServiceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ipc(error) => write!(f, "IPC: {error}"),
            Self::Runtime(error) => write!(f, "runtime: {error}"),
            Self::Storage(error) => write!(f, "storage: {error}"),
            Self::MixedPolicies { first, conflicting } => write!(
                f,
                "journal holds mixed runtime durability policies ({first:?} and {conflicting:?}); ipc-serve recovers one policy per database"
            ),
        }
    }
}

impl std::error::Error for IpcServiceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Ipc(error) => Some(error),
            Self::Runtime(error) => Some(error),
            Self::Storage(error) => Some(error),
            Self::MixedPolicies { .. } => None,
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
    vb_core::CompiledWorkflow::try_from_parts(parts)
        .map_err(|_| vb_ipc::server::WorkflowResolutionError::InvalidArtifact)
}

const STARTUP_HEADER_SCAN_LIMIT: usize = 65_536;

impl IpcJournalService {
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

/// Derives the runtime durability policy for recovery from the journal's own
/// persisted admissions. Recovery validates each accepted artifact against the
/// runtime policy, so every run admitted into one `--db` must share a single
/// policy; this returns that sole policy, defaulting to `Strict` when no
/// admission has been hydrated. When two distinct policies are present it fails
/// loudly via `IpcServiceError::MixedPolicies` rather than aborting order-
/// dependently inside recovery. A storage/scan failure falls back to `Strict`
/// (the previous default) instead of aborting startup.
fn detect_admission_policy(
    journal: &vb_storage::FjallJournal,
) -> Result<vb_core::policy::RuntimePolicy, IpcServiceError> {
    let row_limit = std::num::NonZeroUsize::new(STARTUP_HEADER_SCAN_LIMIT)
        .unwrap_or(std::num::NonZeroUsize::MIN);
    let byte_limit = std::num::NonZeroUsize::new(startup::STARTUP_ENCODED_BYTE_SCAN_LIMIT)
        .unwrap_or(std::num::NonZeroUsize::MIN);
    let mut first: Option<vb_core::policy::RuntimePolicy> = None;
    let scan = journal.try_for_each_startup_run_bounded(row_limit, byte_limit, |run| {
        let events = match journal.events_for_run_full(run) {
            Ok(events) => events,
            Err(_) => return Ok(()),
        };
        let admission = match vb_runtime::recovery::hydrate_run_admission_from_events(&events) {
            Some(admission) => admission,
            None => return Ok(()),
        };
        let policy = admission.policy();
        match first {
            None => {
                first = Some(policy);
                Ok(())
            }
            Some(prev) if prev == policy => Ok(()),
            Some(prev) => Err(IpcServiceError::MixedPolicies {
                first: prev,
                conflicting: policy,
            }),
        }
    });
    match scan {
        Ok(()) => Ok(first.unwrap_or(vb_core::policy::RuntimePolicy::Strict)),
        Err(vb_storage::journal::startup_discovery::StartupDiscoveryError::Visitor(error)) => {
            Err(error)
        }
        Err(_) => Ok(vb_core::policy::RuntimePolicy::Strict),
    }
}

#[cfg(test)]
#[path = "ipc_startup_recovery_tests.rs"]
mod startup_recovery_tests;

#[cfg(test)]
#[path = "ipc_restart_tests.rs"]
mod ipc_restart_tests;
