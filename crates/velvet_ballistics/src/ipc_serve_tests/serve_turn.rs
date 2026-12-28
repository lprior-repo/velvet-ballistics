use super::*;

#[test]
fn serve_turn_replays_tlc_flush_boundaries() -> TestResult {
    let rows = include_str!("../../tests/fixtures/serve_turn.txt");
    check_assert_eq!(rows.lines().count(), 3);
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [fault, result, committed, pending, commands] = fields[..] else {
            return Err(row.into());
        };
        let dir = tempfile::tempdir()?;
        let service = service(&dir)?;
        let run = vb_core::RunId::new(42);
        let blocked = vb_core::RunId::new(43);
        let duplicate = match fault {
            "first" => Some(0),
            "last" => Some(64),
            "none" => None,
            _ => return Err(row.into()),
        };
        if duplicate.is_some() {
            service.journal.append_journaled(&event(blocked, 0, 1))?;
        }
        for seq in 0..65 {
            let item = if Some(seq) == duplicate {
                event(blocked, 0, 2)
            } else {
                event(run, seq, 7)
            };
            service.queue.enqueue_journaled(item)?;
        }
        let mut runtime = vb_runtime::runtime::Runtime::new_for_tests_and_benchmarks_only(
            NonZeroUsize::MIN,
            vb_runtime::shard::ShardConfig::default(),
        )?;
        runtime.inspect_run(run, 1)?;
        let mut server = vb_ipc::server::IpcServer::bind(&dir.path().join("s"))?;
        let mut resolver = StorageWorkflowResolver {
            journal: Arc::clone(&service.journal),
            available_names: Default::default(),
        };
        let observed = match service.turn(
            &mut server,
            &mut runtime,
            &mut resolver,
            Some(std::time::Duration::ZERO),
        ) {
            Ok(true) => "alive",
            Err(IpcServiceError::Storage(vb_storage::JournalError::DuplicateEvent {
                run: found,
                seq,
            })) if found == blocked && seq == vb_storage::EventSeq::new(0) => "duplicate",
            other => return Err(format!("{row}: {other:?}").into()),
        };
        check_assert_eq!(observed, result);
        let expected: Vec<_> = (0..committed.parse::<u64>()?)
            .map(|seq| event(run, seq, 7))
            .collect();
        check_assert_eq!(service.journal.events_for_run(run)?, expected);
        if duplicate.is_some() {
            check_assert_eq!(
                service.journal.events_for_run(blocked)?,
                vec![event(blocked, 0, 1)]
            );
        }
        check_assert_eq!(
            service
                .queue
                .pending_profile_counts()?
                .journaled
                .to_string(),
            pending
        );
        let depth = runtime
            .collect_metrics()
            .shards
            .iter()
            .map(|s| s.command_queue_depth)
            .sum::<u32>();
        check_assert_eq!(depth, commands.parse::<u32>()?);
    }
    Ok(())
}
