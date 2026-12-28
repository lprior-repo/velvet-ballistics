fn action_loop_workflow(items: i64) -> Result<vb_core::workflow::CompiledWorkflow, String> {
    use vb_core::workflow::node;
    let (s, v) = (StepIdx::new, SlotIdx::new);
    let list = vb_core::workflow::CompiledInputSlot {
        slot: v(0),
        kind: vb_core::InputSlotKind::List,
        constraint: vb_core::CompiledInputConstraint::required(),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("action_loop"),
        digest: WorkflowDigest::from_bytes([0x4C; 32]),
        nodes: Box::from([
            node(
                s(0),
                CompiledNodeKind::ForEachStart {
                    input: v(0),
                    item_slot: v(1),
                    limit: u32::try_from(items).map_err(|e| e.to_string())?.into(),
                    body: s(1),
                    done: s(3),
                },
                Some(v(2)),
                None,
            ),
            node(
                s(1),
                CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: v(1),
                },
                Some(v(3)),
                Some(s(2)),
            ),
            node(
                s(2),
                CompiledNodeKind::ForEachNext {
                    iterator_slot: v(2),
                    body: s(1),
                    done: s(3),
                },
                Some(v(1)),
                None,
            ),
            node(
                s(3),
                CompiledNodeKind::ForEachJoin { output: v(2) },
                Some(v(4)),
                Some(s(4)),
            ),
            node(s(4), CompiledNodeKind::Finish { result: v(4) }, None, None),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 5,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([list]),
    })
    .map_err(|error| format!("action loop: {error:?}"))
}

/// Runs a loop of `items` passes with one action each under `tickets` and `cost`, and
/// gives the actions that were issued before the run stopped.
fn issued_under(
    items: i64,
    tickets: u32,
    cost: u64,
) -> Result<(u64, bool), proptest::test_runner::TestCaseError> {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(5_304);
    let workflow =
        action_loop_workflow(items).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut budget = vb_core::AggregateResourceBudget::from_workflow(&workflow)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    proptest::prop_assert_eq!(i64::from(budget.max_action_tickets), items);
    budget.max_action_tickets = tickets;
    budget.max_cost_units = cost;
    let mut store = vb_core::ValueStore::new();
    let list = store.insert_list((0..items).map(SlotValue::I64).collect::<Vec<_>>())?;
    let mut frame = vb_core::new_run_frame(run, &workflow)?;
    frame.write_slot(SlotIdx::ZERO, SlotValue::List(list))?;
    let digest = workflow.digest();
    let steps = frame.step_count();
    shard.admit_run_state(
        run,
        crate::shard::RunState {
            registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
            frame,
            run_attempt: core::num::NonZeroU16::MIN,
            workflow,
            store,
            action_attempts: crate::shard::helpers::new_action_attempts(steps),
            admission: Some(crate::admission::RunAdmission::with_budget(
                digest,
                run,
                crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
                vb_core::RuntimePolicy::Relaxed,
                budget,
            )),
            run_started_millis: crate::shard::helpers::wall_clock_millis_since_epoch(),
            collect_states: crate::primitives::collect::CollectStates::new(),
            journal_bytes_written: 0,
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0,
            )),
        },
        RuntimeState::Running,
    )?;
    let mut issued = 0;
    for _ in 0..100 {
        shard.tick()?;
        let Some(ticket) = shard.pending_action_get(run) else {
            if shard.run_state_get(run).is_none() {
                break;
            }
            continue;
        };
        issued += 1;
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket,
            output: ActionOutputReady {
                output_slot: SlotIdx::new(3),
                value: SlotValue::I64(1),
                taint: Taint::Clean,
                encoded_len: 2,
            },
        })?;
        shard.tick()?;
    }
    Ok((issued, shard.counters().snapshot().runs_completed == 1))
}

#[test]
fn a_loop_issues_as_many_tickets_as_its_budget_counts() -> proptest::test_runner::TestCaseResult {
    proptest::prop_assert_eq!(issued_under(3, 3, 12)?, (3, true));
    proptest::prop_assert_eq!(issued_under(3, 2, 12)?, (2, false));
    proptest::prop_assert_eq!(issued_under(3, 3, 2)?, (2, false));
    Ok(())
}

/// An older release counted the action of the loop once and still ran every pass.
#[test]
fn a_run_with_an_older_budget_record_goes_on_through_the_loop()
-> proptest::test_runner::TestCaseResult {
    proptest::prop_assert_eq!(issued_under(3, 1, 4)?, (3, true));
    Ok(())
}

/// Every loop and admission record of `specs/tla/LoopLimits.tla`, on a real shard.
#[test]
fn loop_limits_replay_tlc_runs() -> proptest::test_runner::TestCaseResult {
    let mut rows = 0;
    for line in include_str!("../../../tests/fixtures/loop_limits.txt").lines() {
        let fields = line.split('|').collect::<Vec<_>>();
        let &[passes, tickets, cost, issued, ending] = fields.as_slice() else {
            return Err(proptest::test_runner::TestCaseError::fail(line));
        };
        let number = |text: &str| {
            text.parse::<u32>()
                .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))
        };
        let expected = (u64::from(number(issued)?), ending == "Finished");
        proptest::prop_assert_eq!(
            issued_under(
                i64::from(number(passes)?),
                number(tickets)?,
                u64::from(number(cost)?)
            )?,
            expected,
            "{}",
            line
        );
        rows += 1;
    }
    proptest::prop_assert_eq!(rows, 156);
    Ok(())
}
