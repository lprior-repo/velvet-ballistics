fn tiny_journal_contract() -> ResourceContract {
    ResourceContract {
        max_journal_batch_bytes: 1,
        ..ResourceContract::DEFAULT
    }
}

fn tiny_journal_finished_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_const = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("tiny_journal_finished"),
        digest: WorkflowDigest::from_bytes([21; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: tiny_journal_contract(),
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn tiny_journal_chain_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let mut nodes = Vec::new();
    for step in 0..6u16 {
        nodes.push(vb_core::workflow::node(
            StepIdx::new(step),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::new(0)),
            Some(StepIdx::new(step + 1)),
        ));
    }
    nodes.push(vb_core::workflow::node(
        StepIdx::new(6),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("tiny_journal_chain"),
        digest: WorkflowDigest::from_bytes([22; 32]),
        nodes: nodes.into_boxed_slice(),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(1)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: tiny_journal_contract(),
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn tiny_journal_ask_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_prompt = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let set_timeout = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let ask = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Ask {
            prompt: SlotIdx::ZERO,
            timeout_slot: Some(SlotIdx::new(1)).into(),
        },
        Some(vb_core::ids::SlotIdx::new(2)),
        Some(StepIdx::new(3)),
    );
    let resume = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::AskResume {
            answer: SlotIdx::new(2),
        },
        None,
        Some(StepIdx::new(4)),
    );
    let finish_node = vb_core::workflow::node(
        StepIdx::new(4),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(2),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("tiny_journal_ask"),
        digest: WorkflowDigest::from_bytes([23; 32]),
        nodes: Box::from([set_prompt, set_timeout, ask, resume, finish_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([
            ConstValue::Symbol(vb_core::ids::SymbolId::new(1)),
            ConstValue::I64(10),
        ]),
        slot_count: 3,
        symbols_count: 2,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: tiny_journal_contract(),
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

#[test]
fn finish_budget_replays_tlc_edges() -> Result<(), Box<dyn std::error::Error>> {
    use crate::shard::transitions::TransitionOutcome;
    let rows = include_str!("../../../tests/fixtures/finish_budget.txt");
    check_assert_eq!(rows.lines().count(), 3);
    for row in rows.lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let &[limit, writes, ended] = fields.as_slice() else {
            return Err(row.into());
        };
        let run = RunId::new(808);
        let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
        let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
        let workflow = tiny_journal_finished_workflow().ok_or("missing finish plan")?;
        let digest = workflow.digest();
        let mut state = crate::shard::helpers::make_run_state(workflow, run).ok_or("no state")?;
        let event = RuntimeJournalEvent::RunFinished {
            run,
            result: SlotIdx::ZERO,
            attempt: 1,
        };
        let size = measured_journal_bytes(core::slice::from_ref(&event))?;
        let bound = size
            .checked_sub(1)
            .and_then(|n| n.checked_add(limit.parse().ok()?))
            .ok_or("invalid bound")?;
        state.journal_bytes_written = 1;
        state.admission = Some(RunAdmission::with_budget(
            digest,
            run,
            CapabilitySet::empty(),
            vb_core::policy::RuntimePolicy::Relaxed,
            journal_bytes_budget(bound),
        ));
        shard.admit_run_state(run, state, crate::shard::RuntimeState::Initial)?;
        let state = shard.take_run_state(run)?;
        match shard.finish_run(run, state)? {
            TransitionOutcome::Applied => check_assert_eq!(ended, "TRUE"),
            TransitionOutcome::JournalBudgetExceeded(state) => {
                check_assert_eq!(ended, "FALSE");
                check_assert_eq!(state.journal_bytes_written, 1);
            }
        }
        let actual = journal.snapshot()?;
        check_assert_eq!(actual.len(), writes.parse::<usize>()?);
        check_condition!(actual.iter().all(|row| *row == event));
        check_assert_eq!(shard.terminal_runs_contains(run), ended == "TRUE");
        check_assert_eq!(
            shard.counters().snapshot().runs_completed,
            writes.parse::<u64>()?
        );
    }
    Ok(())
}

/// A positive-cost plan whose selected branch finishes without an external action.
#[cfg(not(kani))]
pub(crate) fn charged_finish_plan() -> Result<vb_core::CompiledWorkflow, Box<dyn std::error::Error>>
{
    drive_commit_model::plan("finish")
}
