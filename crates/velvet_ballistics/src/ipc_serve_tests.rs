use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn event(run: vb_core::RunId, seq: u64, digest: u8) -> vb_storage::JournalEvent {
    vb_storage::JournalEvent::RunAccepted {
        run,
        seq: vb_storage::EventSeq::new(seq),
        workflow: vb_core::WorkflowDigest::from_bytes([digest; 32]),
    }
}

fn service(temp: &tempfile::TempDir) -> Result<IpcJournalService, vb_storage::JournalError> {
    Ok(IpcJournalService {
        journal: Arc::new(vb_storage::FjallJournal::open(temp.path(), None)?),
        queue: Arc::new(vb_storage::JournalWriterQueue::new(
            128,
            64,
            vb_storage::StorageLimits::DEFAULT,
        )?),
    })
}

#[test]
fn service_turn_commits_accepted_journal_work_before_shutdown() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    let run = vb_core::RunId::new(42);
    let accepted = event(run, 0, 7);
    service.queue.enqueue_journaled(accepted.clone())?;
    let socket = dir.path().join("s");
    let mut server = vb_ipc::server::IpcServer::bind(&socket)?;
    let mut runtime = vb_runtime::runtime::Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: Default::default(),
    };
    check_assert_eq!(
        service.turn(
            &mut server,
            &mut runtime,
            &mut resolver,
            Some(std::time::Duration::ZERO)
        )?,
        true
    );
    check_assert_eq!(service.journal.events_for_run(run)?, vec![accepted]);
    check_assert_eq!(service.queue.pending_profile_counts()?.journaled, 0);
    std::fs::remove_file(socket)?;
    Ok(())
}

#[test]
fn service_turn_preserves_and_reports_failed_journal_staging() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    let run = vb_core::RunId::new(43);
    service.journal.append_journaled(&event(run, 0, 1))?;
    service.queue.enqueue_journaled(event(run, 0, 2))?;
    let socket = dir.path().join("s");
    let mut server = vb_ipc::server::IpcServer::bind(&socket)?;
    let mut runtime = vb_runtime::runtime::Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: Default::default(),
    };
    let result = service.turn(
        &mut server,
        &mut runtime,
        &mut resolver,
        Some(std::time::Duration::ZERO),
    );
    check_condition!(
        matches!(result, Err(IpcServiceError::Storage(vb_storage::JournalError::DuplicateEvent { run: found, seq })) if found == run && seq == vb_storage::EventSeq::new(0))
    );
    check_assert_eq!(service.queue.pending_profile_counts()?.journaled, 1);
    check_assert_eq!(service.journal.events_for_run(run)?, vec![event(run, 0, 1)]);
    std::fs::remove_file(socket)?;
    Ok(())
}

#[test]
fn shutdown_acknowledgement_follows_all_65_owned_queue_events_before_exit() -> TestResult {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    let socket = dir.path().join("s");
    let mut server = vb_ipc::server::IpcServer::bind(&socket)?;
    let mut client = std::os::unix::net::UnixStream::connect(&socket)?;
    client.set_read_timeout(Some(std::time::Duration::from_millis(200)))?;
    let runtime_journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    let mut runtime = vb_runtime::runtime::Runtime::new(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
        runtime_journal,
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: Default::default(),
    };
    check_condition!(service.turn(
        &mut server,
        &mut runtime,
        &mut resolver,
        Some(std::time::Duration::ZERO)
    )?);
    let run = vb_core::RunId::new(504);
    let accepted: Vec<_> = (0..65).map(|seq| event(run, seq, 7)).collect();
    for item in &accepted {
        service.queue.enqueue_journaled(item.clone())?;
    }
    let header = vb_ipc::IpcFrameHeader::new(vb_ipc::IpcCommand::Shutdown, 0, 501, 0);
    client.write_all(&header.encode()?)?;
    let alive = service.turn(
        &mut server,
        &mut runtime,
        &mut resolver,
        Some(std::time::Duration::from_millis(10)),
    )?;
    let mut bytes = [0; vb_ipc::IPC_HEADER_LEN];
    client.read_exact(&mut bytes)?;
    let response = vb_ipc::IpcFrameHeader::decode(&bytes, vb_ipc::MaxPayloadBytes::DEFAULT)?;
    let mut payload = vec![0; usize::try_from(response.payload_len)?];
    client.read_exact(&mut payload)?;
    check_assert_eq!(response.correlation, 501);
    check_assert_eq!(
        postcard::from_bytes::<vb_ipc::server::IpcResponse>(&payload)?,
        vb_ipc::server::IpcResponse::ShuttingDown
    );
    check_condition!(!alive);
    check_assert_eq!(service.queue.pending_profile_counts()?.journaled, 0);
    check_assert_eq!(service.journal.events_for_run(run)?, accepted);
    std::fs::remove_file(socket)?;
    Ok(())
}

#[test]
fn failed_owned_shutdown_reports_wire_error_and_typed_storage_failure() -> TestResult {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    let socket = dir.path().join("s");
    let mut server = vb_ipc::server::IpcServer::bind(&socket)?;
    let mut client = std::os::unix::net::UnixStream::connect(&socket)?;
    client.set_read_timeout(Some(std::time::Duration::from_millis(200)))?;
    let runtime_journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    let mut runtime = vb_runtime::runtime::Runtime::new(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
        runtime_journal,
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: Default::default(),
    };
    check_condition!(service.turn(
        &mut server,
        &mut runtime,
        &mut resolver,
        Some(std::time::Duration::ZERO)
    )?);
    let run = vb_core::RunId::new(505);
    service.journal.insert_event_unchecked(&event(run, 64, 9))?;
    for seq in 0..65 {
        service.queue.enqueue_journaled(event(run, seq, 7))?;
    }
    client.write_all(
        &vb_ipc::IpcFrameHeader::new(vb_ipc::IpcCommand::Shutdown, 0, 502, 0).encode()?,
    )?;
    let result = service.turn(
        &mut server,
        &mut runtime,
        &mut resolver,
        Some(std::time::Duration::from_millis(10)),
    );
    check_condition!(
        matches!(result, Err(IpcServiceError::Storage(vb_storage::JournalError::DuplicateEvent { run: found, seq })) if found == run && seq == vb_storage::EventSeq::new(64))
    );
    let mut bytes = [0; vb_ipc::IPC_HEADER_LEN];
    client.read_exact(&mut bytes)?;
    let header = vb_ipc::IpcFrameHeader::decode(&bytes, vb_ipc::MaxPayloadBytes::DEFAULT)?;
    let mut payload = vec![0; usize::try_from(header.payload_len)?];
    client.read_exact(&mut payload)?;
    check_assert_eq!(header.correlation, 502);
    check_condition!(matches!(
        postcard::from_bytes::<vb_ipc::server::IpcResponse>(&payload)?,
        vb_ipc::server::IpcResponse::RuntimeError { .. }
    ));
    check_assert_eq!(service.queue.pending_profile_counts()?.journaled, 1);
    Ok(())
}

/// Clients were told these commands were accepted. No socket is ready, so only
/// the engine's own backlog can keep the turns short.
#[test]
fn a_backlog_is_worked_off_without_waiting_for_the_socket() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    let mut server = vb_ipc::server::IpcServer::bind(&dir.path().join("s"))?;
    let mut runtime = vb_runtime::runtime::Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
    )?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: Default::default(),
    };
    for correlation in 0..40 {
        runtime.inspect_run(vb_core::RunId::new(9), correlation)?;
    }
    let wait = std::time::Duration::from_millis(100);
    let started = std::time::Instant::now();
    for _ in 0..40 {
        check_condition!(service.turn(&mut server, &mut runtime, &mut resolver, Some(wait))?);
    }
    check_condition!(started.elapsed() < std::time::Duration::from_secs(2));
    let waiting = runtime
        .collect_metrics()
        .shards
        .iter()
        .map(|s| s.command_queue_depth)
        .sum::<u32>();
    check_assert_eq!(waiting, 0);
    let idle = std::time::Instant::now();
    check_condition!(service.turn(&mut server, &mut runtime, &mut resolver, Some(wait))?);
    check_condition!(idle.elapsed() >= wait);
    Ok(())
}

#[test]
fn a_turn_waits_for_the_next_work_of_the_engine_at_most() -> TestResult {
    use std::time::{Duration, Instant};
    let limit = Duration::from_millis(100);
    let now = Instant::now();
    let after = |millis| now.checked_add(Duration::from_millis(millis));
    let later = now.checked_add(limit).ok_or("clock")?;
    check_assert_eq!(turn_wait(limit, now, None), limit);
    check_assert_eq!(turn_wait(limit, now, Some(now)), Duration::ZERO);
    check_assert_eq!(turn_wait(limit, later, Some(now)), Duration::ZERO);
    check_assert_eq!(turn_wait(limit, now, after(30)), Duration::from_millis(30));
    check_assert_eq!(turn_wait(limit, now, after(500)), limit);
    Ok(())
}

/// Regression: the client was told that the shutdown failed, and the server then
/// reported a clean end although accepted commands were lost.
#[test]
fn a_shutdown_that_loses_an_accepted_command_is_no_clean_end() -> TestResult {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir()?;
    let service = service(&dir)?;
    let socket = dir.path().join("s");
    let mut server = vb_ipc::server::IpcServer::bind(&socket)?;
    let mut client = std::os::unix::net::UnixStream::connect(&socket)?;
    client.set_read_timeout(Some(std::time::Duration::from_millis(200)))?;
    let mut runtime = vb_runtime::runtime::Runtime::new_for_tests_and_benchmarks_only(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
    )?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: Default::default(),
    };
    let limit = Some(std::time::Duration::from_millis(10));
    check_condition!(service.turn(&mut server, &mut runtime, &mut resolver, limit)?);
    // Two commands of a run that does not exist: the first one stops the drain.
    for _ in 0..2 {
        runtime.kill_run(vb_core::RunId::new(77))?;
    }
    client.write_all(
        &vb_ipc::IpcFrameHeader::new(vb_ipc::IpcCommand::Shutdown, 0, 503, 0).encode()?,
    )?;
    let mut end = Ok(true);
    for _ in 0..3 {
        end = service.turn(&mut server, &mut runtime, &mut resolver, limit);
        if !matches!(end, Ok(true)) {
            break;
        }
    }
    let mut bytes = [0; vb_ipc::IPC_HEADER_LEN];
    client.read_exact(&mut bytes)?;
    let header = vb_ipc::IpcFrameHeader::decode(&bytes, vb_ipc::MaxPayloadBytes::DEFAULT)?;
    let mut payload = vec![0; usize::try_from(header.payload_len)?];
    client.read_exact(&mut payload)?;
    check_condition!(matches!(
        postcard::from_bytes::<vb_ipc::server::IpcResponse>(&payload)?,
        vb_ipc::server::IpcResponse::RuntimeError { .. }
    ));
    check_condition!(matches!(end, Err(IpcServiceError::ShutdownUnfinished)));
    Ok(())
}

#[path = "ipc_serve_tests/prepare_runtime.rs"]
mod prepare_runtime;
#[path = "ipc_serve_tests/serve_turn.rs"]
mod serve_turn;
#[path = "ipc_serve_tests/checkpoint_server.rs"]
mod checkpoint_server;
