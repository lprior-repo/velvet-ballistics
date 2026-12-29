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
        let case = TurnCase {
            row,
            result,
            committed: committed.parse()?,
            pending,
            commands: commands.parse()?,
            duplicate: match fault {
                "first" => Some(0),
                "last" => Some(64),
                "none" => None,
                _ => return Err(row.into()),
            },
        };
        case.replay(None)?;
        case.replay(Some(&IpcReporter::new()?))?;
    }
    Ok(())
}

struct TurnCase<'a> {
    row: &'a str,
    result: &'a str,
    committed: u64,
    pending: &'a str,
    commands: u32,
    duplicate: Option<u64>,
}

impl TurnCase<'_> {
    fn seed(
        &self,
        service: &IpcJournalService,
        run: vb_core::RunId,
        blocked: vb_core::RunId,
    ) -> TestResult {
        if self.duplicate.is_some() {
            service.journal.append_journaled(&event(blocked, 0, 1))?;
        }
        for seq in 0..65 {
            let item = if Some(seq) == self.duplicate {
                event(blocked, 0, 2)
            } else {
                event(run, seq, 7)
            };
            service.queue.enqueue_journaled(item)?;
        }
        Ok(())
    }
    fn replay(&self, reporter: Option<&IpcReporter>) -> TestResult {
        let dir = tempfile::tempdir()?;
        let service = service(&dir)?;
        let run = vb_core::RunId::new(42);
        let blocked = vb_core::RunId::new(43);
        self.seed(&service, run, blocked)?;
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
        DRAIN_OBSERVATIONS.with_borrow_mut(Vec::clear);
        let outcome = match reporter {
            Some(output) => service.turn_or_drain(&mut server, &mut runtime, &mut resolver, output),
            None => service.turn(
                &mut server,
                &mut runtime,
                &mut resolver,
                Some(std::time::Duration::ZERO),
            ),
        };
        self.check_outcome(outcome, blocked)?;
        self.check_journal(&service, run, blocked)?;
        self.check_cleanup(&runtime, reporter.is_some())
    }
    fn check_outcome(
        &self,
        outcome: Result<bool, IpcServiceError>,
        blocked: vb_core::RunId,
    ) -> TestResult {
        let observed = match outcome {
            Ok(true) => "alive",
            Err(IpcServiceError::Storage(vb_storage::JournalError::DuplicateEvent {
                run: found,
                seq,
            })) if found == blocked && seq == vb_storage::EventSeq::new(0) => "duplicate",
            other => return Err(format!("{}: {other:?}", self.row).into()),
        };
        check_assert_eq!(observed, self.result);
        Ok(())
    }
    fn check_journal(
        &self,
        service: &IpcJournalService,
        run: vb_core::RunId,
        blocked: vb_core::RunId,
    ) -> TestResult {
        let expected: Vec<_> = (0..self.committed).map(|seq| event(run, seq, 7)).collect();
        check_assert_eq!(service.journal.events_for_run(run)?, expected);
        if self.duplicate.is_some() {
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
            self.pending
        );
        Ok(())
    }
    fn check_cleanup(&self, runtime: &vb_runtime::runtime::Runtime, wrapped: bool) -> TestResult {
        let depth = runtime
            .collect_metrics()
            .shards
            .iter()
            .map(|s| s.command_queue_depth)
            .sum::<u32>();
        let calls = DRAIN_OBSERVATIONS.take();
        // TLC stops at the turn boundary. Only the outer loop drains the commands
        // still pending there, once per failure even when the tick ran already.
        if wrapped && self.result == "duplicate" {
            check_assert_eq!(
                calls,
                vec![Ok(usize::try_from(self.commands)?)],
                "{}",
                self.row
            );
            check_assert_eq!(depth, 0);
        } else {
            check_condition!(calls.is_empty());
            check_assert_eq!(depth, self.commands);
        }
        Ok(())
    }
}
