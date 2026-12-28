fn action_loop_workflow(items: i64) -> Result<vb_core::workflow::CompiledWorkflow, String> {
    use vb_core::workflow::node;
    let (s, v) = (StepIdx::new, SlotIdx::new);
    let limit = u32::try_from(items).map_err(|error| error.to_string())?;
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
                    limit: limit.into(),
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
        resource_contract: ResourceContract {
            max_collect_items: ResourceContract::DEFAULT.max_collect_items.max(limit),
            ..ResourceContract::DEFAULT
        },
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
    issued_after(items, items, |_| (tickets, cost), 0)
}

/// The same for a list of `items` in a loop that may take `limit`, in a run whose record is
/// made of the limits of the plan, after it has spent `spent` attempts.
fn issued_after(
    limit: i64,
    items: i64,
    record: impl FnOnce((u32, u64)) -> (u32, u64),
    spent: u64,
) -> Result<(u64, bool), proptest::test_runner::TestCaseError> {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(5_304);
    let workflow =
        action_loop_workflow(limit).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut budget = vb_core::AggregateResourceBudget::from_workflow(&workflow)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    proptest::prop_assert_eq!(i64::from(budget.max_action_tickets), limit);
    (budget.max_action_tickets, budget.max_cost_units) =
        record((budget.max_action_tickets, budget.max_cost_units));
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
    shard.fencing_tokens.restore_issued(
        run,
        crate::shard::Issued {
            last: crate::shard::issued::Call {
                run_attempt: 1,
                step: u16::MAX,
                ..crate::shard::issued::Call::default()
            },
            tickets: spent / 4,
            cost: spent,
        },
    );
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

/// The passes of this loop may cost 120,000. The plan is cut at 100,000, and a run stops only
/// when it has spent that, whichever release admitted it.
#[test]
fn a_loop_past_the_ceiling_stops_at_the_ceiling() -> proptest::test_runner::TestCaseResult {
    let new = |plan| plan;
    let older = |_| (1, 4);
    for (spent, expected) in [
        (0, (3, true)),
        (99_997, (3, true)),
        (99_998, (2, false)),
        (100_000, (0, false)),
    ] {
        proptest::prop_assert_eq!(issued_after(30_000, 3, new, spent)?, expected);
        proptest::prop_assert_eq!(issued_after(30_000, 3, older, spent)?, expected);
    }
    Ok(())
}

/// Every loop and admission record of `specs/tla/LoopLimits.tla`, on a real shard. The model
/// has a ceiling of 5. Where it cuts an older record, the shard gets the limits of the row;
/// `loop_limits_replay_tlc_ceilings` in vb_core shows that they are the ones of the record.
#[test]
fn loop_limits_replay_tlc_runs() -> proptest::test_runner::TestCaseResult {
    let mut rows = 0;
    for line in include_str!("../../../tests/fixtures/loop_limits.txt").lines() {
        let fields = line.split('|').collect::<Vec<_>>();
        let &[
            passes,
            mut tickets,
            mut cost,
            held_tickets,
            held_cost,
            issued,
            ending,
        ] = fields.as_slice()
        else {
            return Err(proptest::test_runner::TestCaseError::fail(line));
        };
        let number = |text: &str| {
            text.parse::<u32>()
                .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))
        };
        if number(passes)? > 5 && (tickets, cost) == ("1", "4") {
            (tickets, cost) = (held_tickets, held_cost);
        }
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
    proptest::prop_assert_eq!(rows, 336);
    Ok(())
}
