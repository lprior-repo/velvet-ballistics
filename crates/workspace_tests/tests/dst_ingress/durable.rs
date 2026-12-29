use super::*;
use vb_runtime::shard::helpers::timer::with_test_time;
#[path = "durable/network.rs"]
mod network;
use network::{Archive, Link};
use std::time::Duration;
use vb_core::{AggregateResourceBudget, CapabilitySet, SlotIdx, StepIdx};
use vb_ipc::{client::IpcClient, server::IpcServer};
use vb_storage::{RunInputBinding, RunPolicyPin, admission::AcceptedArtifact, compat};

const ROWS: &str = include_str!("../fixtures/ipc_durability.txt");
const EXPECTED_ROWS: usize = 688;
const EXPECTED_GROUPS: usize = 98;

/// Rows another run queues after the drive (`OtherRows` in IpcDurability.tla).
const OTHER_ROWS: u64 = 8;
const OTHER_RUN: RunId = RunId::new(0x0ff);

struct Trace<'a> {
    adapter: &'a str,
    profile: DurabilityProfile,
    capacity: usize,
    command: IpcCommand,
    cut: usize,
}

impl Trace<'_> {
    /// Rows of the other run in the queue after turn `index` (`Held` in the model).
    fn other_rows(&self, index: usize) -> TestResult<usize> {
        let shared = self.adapter == "direct" && self.profile == DurabilityProfile::Journaled;
        if shared && index < self.cut && (3..=5).contains(&index) {
            Ok(usize::try_from(OTHER_ROWS)?)
        } else {
            Ok(0)
        }
    }

    fn queue_other_run(&self, node: &Node, index: usize) -> TestResult {
        if index != 3 || self.other_rows(index)? == 0 {
            return Ok(());
        }
        let rows = (0..OTHER_ROWS).map(|seq| JournalEvent::StepStarted {
            run: OTHER_RUN,
            seq: EventSeq::new(seq),
            step: StepIdx::ZERO,
            attempt: 1,
        });
        Ok(node.queue.enqueue_journaled_batch(rows.collect())?)
    }

    fn open(&self, path: &Path) -> TestResult<Node> {
        Node::open_bounded(path, self.profile, 1, self.capacity, self.capacity)
    }

    fn request(
        &self,
        node: &mut Node,
        resolver: &mut Resolver<'_>,
        command: IpcCommand,
        payload: IpcPayload,
    ) -> TestResult<IpcResponse> {
        if self.adapter == "direct" {
            let bytes = postcard::to_allocvec(&payload)?;
            let header = IpcFrameHeader::new(command, 0, CORRELATION, u32::try_from(bytes.len())?);
            return Ok(dispatch_command_with_resolver(
                &header,
                &bytes,
                &mut node.runtime,
                Some(resolver),
            ));
        }
        try_assert_eq!(self.adapter, "socket")?;
        let dir = tempfile::tempdir()?;
        let socket = dir.path().join("durable.sock");
        let mut server = IpcServer::bind(&socket)?;
        let mut client = IpcClient::connect(&socket)?;
        client.set_read_timeout(Some(Duration::from_secs(1)))?;
        client.send_command(command, CORRELATION, &payload)?;
        for _ in 0..8 {
            ensure!(server.poll_once_with_resolver(
                &mut node.runtime,
                Some(Duration::from_millis(1)),
                Some(resolver)
            )?)?;
        }
        let (header, response) = client.recv_response(MaxPayloadBytes::DEFAULT)?;
        try_assert_eq!(
            header,
            IpcFrameHeader::new(command, 0, CORRELATION, header.payload_len)
        )?;
        Ok(response)
    }

    fn replay(&self, workflow: &CompiledWorkflow, rows: &[&str], mut link: Link<'_>) -> TestResult {
        let base = std::time::Instant::now();
        let dir = tempfile::tempdir()?;
        let mut node = self.open(dir.path())?;
        let (inputs, submit, artifact) = submission(&node, workflow)?;
        let mut resolver = Resolver {
            workflow,
            calls: Vec::new(),
        };
        let mut origin = None;
        let mut prefix = Vec::new();
        let recover_turn = self.cut.checked_add(1).ok_or("recovery turn overflow")?;
        ensure!(rows.len() > recover_turn)?;
        let mut completed = false;
        let mut replayed = 0_usize;
        for (index, row) in rows.iter().enumerate() {
            let mut fields = row.split('|').skip(5);
            let [
                Some(turn),
                Some(op),
                Some(result),
                Some(delivery),
                Some(at),
                Some(active),
                Some(queued),
                Some(buffered),
                Some(stable),
                None,
            ] = std::array::from_fn(|_| fields.next())
            else {
                return Err(format!("invalid IPC durability row: {row}").into());
            };
            try_assert_eq!(turn.parse::<usize>()?, index)?;
            try_assert_eq!(op == "Reopen", index == self.cut)?;
            try_assert_eq!(op == "Recover", index == recover_turn)?;
            let at = at.parse::<u64>()?;
            let expected_at = u64::try_from(index)?
                .checked_add(1)
                .and_then(|turn| turn.checked_mul(1000))
                .ok_or("turn timestamp overflow")?;
            try_assert_eq!(at, expected_at)?;
            let instant = base
                .checked_add(Duration::from_millis(at))
                .ok_or("clock overflow")?;
            let lost = self.adapter == "network" && op == "Submit";
            try_assert_eq!(delivery, if lost { "Lost" } else { "Observed" })?;
            let actual = match op {
                "Mismatch" | "Submit" | "Duplicate" | "Cancel" => {
                    let (command, payload) = if op == "Cancel" {
                        (IpcCommand::CancelRun, IpcPayload::CancelRun { run_id: RUN })
                    } else if (self.command == IpcCommand::SubmitRun) == (op != "Mismatch") {
                        (self.command, IpcPayload::SubmitRun(submit.clone()))
                    } else {
                        (self.command, IpcPayload::SubmitRunInline(submit.clone()))
                    };
                    let reply = with_test_time(instant, Some(at), || {
                        if self.adapter == "network" {
                            link.request(&mut node, &mut resolver, command, payload, at, lost)
                        } else {
                            self.request(&mut node, &mut resolver, command, payload)
                        }
                    })?;
                    if op == "Submit" {
                        let state = node.runtime.inspect_run_state(RUN)?;
                        origin = Some(at);
                        try_assert_eq!(state.run_started_millis, origin)?;
                        try_assert_eq!((state.frame.pc().get(), state.frame.executed()), (0, 0))?;
                    }
                    match reply {
                        IpcResponse::RuntimeError { message }
                            if message == "0x2004: run already exists" =>
                        {
                            "RunAlreadyExists"
                        }
                        IpcResponse::CommandPayloadMismatch => "CommandPayloadMismatch",
                        IpcResponse::AcceptedRun { run_id } if run_id == RUN.get() => "AcceptedRun",
                        other => return Err(format!("unexpected reply {other:?}: {row}").into()),
                    }
                }
                "Resume" => {
                    ensure!(with_test_time(instant, Some(at), || node
                        .runtime
                        .tick_all())?)?;
                    match node.runtime.counters_snapshot().runs_completed {
                        0 => "Set",
                        1 if !completed => {
                            completed = true;
                            "Finished"
                        }
                        other => return Err(format!("unexpected completion count {other}").into()),
                    }
                }
                "Drive" | "Commit" => {
                    match with_test_time(instant, Some(at), || node.runtime.tick_all()) {
                        Ok(true) => "Ok",
                        Err(RuntimeError::StorageJournalAppend { source })
                            if matches!(source.as_ref(), vb_storage::JournalError::QueueFull) =>
                        {
                            "QueueFull"
                        }
                        other => return Err(format!("unexpected tick {other:?}: {row}").into()),
                    }
                }
                "Flush" => {
                    let pending = node.queue.pending_profile_counts()?.journaled;
                    node.flush(pending)?;
                    "Ok"
                }
                "Recover" => {
                    with_test_time(instant, Some(at), || recover(&node.runtime, workflow))?
                }
                "Reopen" => {
                    drop(node);
                    node = self.open(dir.path())?;
                    "Ok"
                }
                _ => return Err(format!("unknown IPC operation: {row}").into()),
            };
            try_assert_eq!(actual, result)?;
            self.queue_other_run(&node, index)?;
            let state = node.runtime.pending_boundary_snapshot(1);
            try_assert_eq!(
                (state.active_run_count(), state.command_queue_depth()),
                (active.parse::<usize>()?, queued.parse::<usize>()?)
            )?;
            let calls = match (index.min(self.cut.saturating_sub(1)), origin) {
                (_, None) => 0,
                (1, Some(_)) => 1,
                _ => 2,
            };
            try_assert_eq!(
                resolver.calls.as_slice(),
                [submit.workflow; 2]
                    .get(..calls)
                    .ok_or("resolution count")?
            )?;
            if active == "1" {
                let live = node.runtime.inspect_run_state(RUN)?;
                let moved = index >= 3;
                try_assert_eq!(
                    (live.frame.pc().get(), live.frame.executed()),
                    (u16::from(moved), u64::from(moved))
                )?;
                try_assert_eq!(live.run_started_millis, origin)?;
            }
            let records = node.journal.events_for_run_full(RUN)?;
            ensure!(records.starts_with(&prefix))?;
            check_prefix(&records, stable, workflow, &artifact, &inputs, origin)?;
            try_assert_eq!(
                node.journal.run_inputs(RUN)?.as_ref(),
                (!records.is_empty()).then_some(&inputs)
            )?;
            let other = self.other_rows(index)?;
            let own = buffered
                .parse::<usize>()?
                .checked_sub(other)
                .ok_or("rows of the other run missing")?;
            node.check_shared_queue(own, other, records.len())?;
            prefix = records;
            replayed = replayed
                .checked_add(1)
                .ok_or("replayed turn count overflow")?;
        }
        try_assert_eq!(replayed, rows.len())?;
        node.check_queue(0)?;
        let state = node.runtime.pending_boundary_snapshot(1);
        try_assert_eq!(
            (state.active_run_count(), state.command_queue_depth()),
            (0, 0)
        )?;
        if completed {
            check_result(&prefix)?;
            let now = base
                .checked_add(Duration::from_secs(30))
                .ok_or("clock overflow")?;
            with_test_time(now, Some(30000), || node.runtime.tick_all())?;
            try_assert_eq!(node.runtime.counters_snapshot().runs_completed, 1)?;
            try_assert_eq!(node.journal.events_for_run_full(RUN)?, prefix)?;
            node.check_queue(0)?;
        } else {
            ensure!(
                prefix.is_empty()
                    || matches!(prefix.last(), Some(JournalEvent::RunCancelled { .. }))
            )?;
        }
        link.finish()
    }
}

fn recover(runtime: &Runtime, workflow: &CompiledWorkflow) -> TestResult<&'static str> {
    let resume = || runtime.recover_and_resume(RUN);
    match runtime.recover_product(RUN) {
        Err(RuntimeError::Recovery { error }) => {
            let expected =
                vb_storage::recovery::RecoveryError::NoRecoveryData { run: RunId::new(0) }
                    .to_string();
            try_assert_eq!(&error, &expected)?;
            try_assert_eq!(resume(), Err(RuntimeError::Recovery { error: expected }))?;
            Ok("NoData")
        }
        Ok(RuntimeRecoveryProduct::CannotResume(product)) => {
            try_assert_eq!(product.reason(), "terminal_state")?;
            try_assert_eq!(product.summary().run, RUN)?;
            try_assert_eq!(product.summary().last_seq, EventSeq::new(7))?;
            try_assert_eq!(
                resume(),
                Err(RuntimeError::RecoveryCannotResume {
                    reason: "terminal_state".into()
                })
            )?;
            Ok("Terminal")
        }
        Ok(RuntimeRecoveryProduct::Resumable(product)) => {
            try_assert_eq!(product.run_id(), RUN)?;
            try_assert_eq!(
                product.boundary_kind(),
                vb_runtime::recovery::RecoveredRunBoundaryKind::None
            )?;
            let s = product.summary();
            try_assert_eq!(
                (s.run, s.workflow, s.first_seq),
                (RUN, Some(workflow.digest()), EventSeq::ZERO)
            )?;
            let outcome = match (
                s.last_seq.get(),
                s.steps_started,
                s.steps_succeeded,
                s.slots_written,
            ) {
                (3, 0, 0, 0) => "ResumeEntry",
                (6, 1, 1, 1) => "ResumeFinish",
                _ => return Err(format!("unexpected recovery boundary: {s:?}").into()),
            };
            resume()?;
            Ok(outcome)
        }
        other => Err(format!("unexpected cold recovery: {other:?}").into()),
    }
}

fn check_prefix(
    records: &[JournalEvent],
    stable: &str,
    workflow: &CompiledWorkflow,
    artifact: &AcceptedArtifact,
    inputs: &RunInputsRecord,
    origin: Option<u64>,
) -> TestResult {
    let mut effects = stable.split('/');
    try_assert_eq!(effects.next(), Some("-"))?;
    let run = RUN;
    let answer = workflow
        .node(StepIdx::ZERO)
        .and_then(|node| node.output.slot())
        .ok_or("missing set output")?;
    for (index, record) in records.iter().enumerate() {
        let seq = EventSeq::new(u64::try_from(index)?);
        let expected = match effects.next() {
            Some("Accepted") => JournalEvent::RunAccepted {
                run,
                seq,
                workflow: workflow.digest(),
            },
            Some("Budget") => JournalEvent::RunAdmissionBudget {
                run,
                seq,
                artifact_digest: artifact.digest,
                input_digest: RunInputBinding::Digest(inputs.input_digest()),
                policy_pin: RunPolicyPin::Pinned(artifact.policy_digest),
                granted_capabilities: CapabilitySet::empty(),
                policy: RuntimePolicy::Strict,
                budget: AggregateResourceBudget::from_workflow(workflow)?,
            },
            Some("Compatibility") => JournalEvent::CompatibilityDecisionEvent {
                run,
                seq,
                decision: compat::decide_boundary(
                    compat::artifact_ir_version_inputs(artifact.artifact_version),
                    compat::schema_version_digest(artifact.artifact_version),
                    compat::schema_version_digest(compat::CURRENT_IR_VERSION),
                ),
            },
            Some("Origin") => JournalEvent::RunBudgetOriginEvent {
                run,
                seq,
                started_millis: origin.ok_or("clock value before submit")?,
            },
            Some("Started") => JournalEvent::StepStarted {
                run,
                seq,
                step: StepIdx::ZERO,
                attempt: 1,
            },
            Some("Answer42") => JournalEvent::SlotWrittenEvent {
                run,
                seq,
                slot: answer,
                attempt: 1,
                value: Some(postcard::to_allocvec(&SlotValue::I64(42))?),
                extra: Some(
                    vb_storage::slot_extra::encode_slot_written_extra(Taint::Clean, None)
                        .map_err(|e| format!("taint: {e:?}"))?,
                ),
            },
            Some("Succeeded") => JournalEvent::StepSucceeded {
                run,
                seq,
                step: StepIdx::ZERO,
                output: answer,
            },
            Some("Finishing") => JournalEvent::StepStarted {
                run,
                seq,
                step: StepIdx::new(1),
                attempt: 1,
            },
            Some("FinishedStep") => JournalEvent::StepSucceeded {
                run,
                seq,
                step: StepIdx::new(1),
                output: SlotIdx::ZERO,
            },
            Some("Finished") => JournalEvent::RunFinished {
                run,
                seq,
                result: answer,
                attempt: 1,
            },
            Some("Cancelled") => JournalEvent::RunCancelled {
                run,
                seq,
                attempt: 1,
                reason: None,
            },
            other => {
                return Err(format!("unexpected durable effect {other:?} for {record:?}").into());
            }
        };
        try_assert_eq!(record, &expected)?;
    }
    try_assert_eq!(effects.next(), None)?;
    Ok(())
}

#[test]
fn ipc_durability_replays_tlc_acknowledgements() -> TestResult {
    let workflow = vb_compile::compile_workflow(SOURCE)?;
    let mut rows: Vec<_> = ROWS.lines().collect();
    ensure!(!rows.is_empty())?;
    let previous = std::env::var_os("VB_DST_IPC_REPLAY")
        .map(Archive::load)
        .transpose()?;
    check_inventory(&rows)?;
    let mut processed_rows: usize = 0;
    let mut processed_groups = 0;
    let mut network_cases = 0;
    for group in rows.chunk_by_mut(|a, b| a.split('|').take(5).eq(b.split('|').take(5))) {
        group.sort_unstable_by_key(|row| {
            row.split('|')
                .nth(5)
                .and_then(|turn| turn.parse::<usize>().ok())
        });
        let first = group.first().ok_or("missing IPC trace")?;
        if previous
            .as_ref()
            .is_some_and(|archive| archive.first != *first)
        {
            continue;
        }
        let mut fields = first.split('|');
        let command = match fields.next() {
            Some("SubmitRun") => IpcCommand::SubmitRun,
            Some("SubmitRunInline") => IpcCommand::SubmitRunInline,
            _ => return Err("invalid submit command".into()),
        };
        let adapter = fields.next().ok_or("missing adapter")?;
        let profile = match fields.next() {
            Some("Strict") => DurabilityProfile::Strict,
            Some("Journaled") => DurabilityProfile::Journaled,
            _ => return Err("invalid profile".into()),
        };
        let capacity = fields.next().ok_or("missing capacity")?.parse()?;
        let cut = fields.next().ok_or("missing cut")?.parse()?;
        let trace = Trace {
            adapter,
            profile,
            capacity,
            command,
            cut,
        };
        if let Some(archive) = &previous {
            try_assert_eq!(adapter, "network")?;
            return trace.replay(&workflow, group, archive.replay());
        }
        if adapter != "network" {
            trace
                .replay(&workflow, group, Link::Local)
                .map_err(|e| format!("{first}: {e}"))?;
        } else {
            network_cases += 1;
            let mut archive = Archive::new(first);
            let result = trace
                .replay(&workflow, group, Link::Record(&mut archive))
                .and_then(|()| trace.replay(&workflow, group, archive.replay()));
            if result.is_err() || std::env::var_os("VB_DST_ARTIFACT_DIR").is_some() {
                archive.save()?;
            }
            result.map_err(|e| format!("{first}: {e}"))?;
        }
        processed_groups += 1;
        processed_rows = processed_rows
            .checked_add(group.len())
            .ok_or("durability row count overflow")?;
    }
    if previous.is_some() {
        return Err("unknown IPC durability trace".into());
    }
    try_assert_eq!(network_cases, 28)?;
    try_assert_eq!(processed_rows, EXPECTED_ROWS)?;
    try_assert_eq!(processed_groups, EXPECTED_GROUPS)?;
    Ok(())
}

fn check_inventory(rows: &[&str]) -> TestResult {
    try_assert_eq!(rows.len(), EXPECTED_ROWS)?;
    let mut traces = std::collections::BTreeSet::new();
    for group in rows.chunk_by(|a, b| a.split('|').take(5).eq(b.split('|').take(5))) {
        let first = group.first().ok_or("missing IPC trace")?;
        let mut fields = first.split('|');
        let key: [_; 5] = std::array::from_fn(|_| fields.next());
        if !traces.insert(key) {
            return Err(format!("duplicate durability trace: {first}").into());
        }
    }
    try_assert_eq!(traces.len(), EXPECTED_GROUPS)?;
    Ok(())
}

#[test]
fn durability_rejects_missing_turn() -> TestResult {
    let rows: Vec<_> = ROWS.lines().skip(1).collect();
    ensure!(check_inventory(&rows).is_err())?;
    Ok(())
}

#[test]
fn durability_rejects_duplicate_trace_replacing_another() -> TestResult {
    // Substitute a complete nonadjacent trace with the same number of turns.
    let mutant = ROWS.replace(
        "SubmitRunInline|direct|Journaled|16|1|",
        "SubmitRunInline|direct|Journaled|15|1|",
    );
    ensure!(mutant != ROWS)?;
    let rows: Vec<_> = mutant.lines().collect();
    let error = check_inventory(&rows)
        .err()
        .ok_or("accepted duplicate trace")?;
    ensure!(error.to_string().contains("duplicate durability trace"))?;
    Ok(())
}
