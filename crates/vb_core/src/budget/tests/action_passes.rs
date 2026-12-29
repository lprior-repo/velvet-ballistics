fn action_in_for_each(limit: u32, copies: u16) -> Vec<CompiledNode> {
    let (s, v) = (StepIdx::new, SlotIdx::new);
    let next = copies.saturating_add(2);
    let done = copies.saturating_add(3);
    let mut nodes = vec![
        node(
            s(0),
            CompiledNodeKind::ForEachStart {
                input: v(0),
                item_slot: v(1),
                limit: limit.into(),
                body: s(1),
                done: s(done),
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
    ];
    for copy in 0..copies {
        let id = copy.saturating_add(2);
        nodes.push(node(
            s(id),
            CompiledNodeKind::Copy { source: v(1) },
            Some(v(3)),
            Some(s(id.saturating_add(1))),
        ));
    }
    nodes.push(node(
        s(next),
        CompiledNodeKind::ForEachNext {
            iterator_slot: v(2),
            body: s(1),
            done: s(done),
        },
        Some(v(1)),
        None,
    ));
    nodes.push(node(
        s(done),
        CompiledNodeKind::Finish { result: v(0) },
        None,
        None,
    ));
    nodes
}

fn whole(nodes: &[CompiledNode]) -> Result<WholeWorkflowBudget, String> {
    WholeWorkflowBudget::compute(nodes, StepIdx::new(0), &ResourceContract::DEFAULT)
        .map_err(|error| error.to_string())
}

#[test]
fn a_loop_counts_one_action_ticket_per_pass() -> Result<(), String> {
    let budget = whole(&action_in_for_each(1_000, 0))?;
    ensure_equal(budget.max_action_tickets, 1_000)?;
    ensure_equal(budget.max_cost_units, 4_000)?;
    let budget = whole(&action_in_for_each(1, 0))?;
    ensure_equal(budget.max_action_tickets, 1)
}

#[test]
fn a_repeat_counts_one_action_ticket_per_attempt() -> Result<(), String> {
    let (s, v) = (StepIdx::new, SlotIdx::new);
    let nodes = [
        node(
            s(0),
            CompiledNodeKind::RepeatStart {
                max_attempts: 7.into(),
                body: s(1),
                done: s(3),
            },
            Some(v(1)),
            None,
        ),
        node(
            s(1),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: v(0),
            },
            Some(v(2)),
            Some(s(2)),
        ),
        node(
            s(2),
            CompiledNodeKind::RepeatCheck {
                attempt_slot: v(1),
                done: s(3),
            },
            None,
            Some(s(1)),
        ),
        node(
            s(3),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: v(0),
            },
            Some(v(2)),
            Some(s(4)),
        ),
        node(s(4), CompiledNodeKind::Finish { result: v(2) }, None, None),
    ];
    ensure_equal(whole(&nodes)?.max_action_tickets, 8)
}

/// Without a loop nothing changed: two steps, two tickets.
#[test]
fn a_plan_without_a_loop_counts_its_action_steps() -> Result<(), String> {
    let (s, v) = (StepIdx::new, SlotIdx::new);
    let call = |id: u16| {
        node(
            s(id),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: v(0),
            },
            Some(v(1)),
            Some(s(id.saturating_add(1))),
        )
    };
    let nodes = [
        call(0),
        call(1),
        node(s(2), CompiledNodeKind::Finish { result: v(1) }, None, None),
    ];
    ensure_equal(whole(&nodes)?.max_action_tickets, 2)
}

/// The cap was 32,768 for every plan, so this one was accepted and failed after about
/// 6,500 items with their actions done.
#[test]
fn an_accepted_plan_can_finish_under_its_step_cap() -> Result<(), String> {
    for (limit, copies) in [(10_000, 3), (8_192, 2), (8_191, 1), (1, 0)] {
        let budget = whole(&action_in_for_each(limit, copies))?;
        BoundednessPolicy::DEFAULT
            .validate(&budget)
            .map_err(|error| error.to_string())?;
        let cap = u64::from(budget.max_steps_executable);
        if cap < budget.max_total_steps {
            return Err(format!("needs {} of {cap} steps", budget.max_total_steps));
        }
        ensure_equal(cap, budget.max_total_steps.max(32_768))?;
    }
    Ok(())
}

fn repeated(max_attempts: u16) -> Result<Vec<CompiledNode>, String> {
    let mut nodes = action_in_for_each(1, 0);
    nodes.first_mut().ok_or("missing repeat start")?.kind = CompiledNodeKind::RepeatStart {
        max_attempts: max_attempts.into(),
        body: StepIdx::new(1),
        done: StepIdx::new(3),
    };
    *nodes.get_mut(2).ok_or("missing repeat control")? = node(
        StepIdx::new(2),
        CompiledNodeKind::RepeatCheck {
            attempt_slot: SlotIdx::new(2),
            done: StepIdx::new(3),
        },
        None,
        Some(StepIdx::new(1)),
    );
    Ok(nodes)
}

/// `repeat: {max_attempts: 30000}` is a "poll until", and older releases accepted it.
#[test]
fn a_loop_past_the_ceiling_is_accepted_and_held_to_the_ceiling() -> Result<(), String> {
    for (passes, tickets, cost) in [
        (25_000, 25_000, 100_000),
        (25_001, 25_001, 100_000),
        (30_000, 30_000, 100_000),
        (65_535, 65_535, 100_000),
    ] {
        let budget = whole(&repeated(passes)?)?;
        ensure_equal(budget.max_action_tickets, tickets)?;
        ensure_equal(budget.max_cost_units, cost)?;
        let trace = budget.max_total_steps + (cost - u64::from(tickets));
        ensure_equal(budget.max_trace_events, trace)?;
        ensure_equal(budget.max_journal_bytes_total, trace * 1_048_576)?;
        BoundednessPolicy::DEFAULT
            .validate(&budget)
            .map_err(|error| error.to_string())?;
    }
    let mut nested = action_in_for_each(1_000, 0);
    *nested.get_mut(1).ok_or("missing action")? = node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(1),
        },
        Some(SlotIdx::new(3)),
        Some(StepIdx::new(2)),
    );
    ensure_equal(whole(&nested)?.max_action_tickets, 1_000)
}

/// The ceilings still refuse a plan that has too many action steps.
#[test]
fn too_many_action_steps_are_refused_with_and_without_a_loop() -> Result<(), String> {
    let refused = |loops: bool| -> Result<BudgetError, String> {
        let steps = 25_001_u16;
        let mut nodes = if loops {
            action_in_for_each(1, 0)
        } else {
            Vec::new()
        };
        let _finish = loops.then(|| nodes.pop());
        for _ in 0..steps {
            let id = u16::try_from(nodes.len()).map_err(|error| error.to_string())?;
            nodes.push(node(
                StepIdx::new(id),
                CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: SlotIdx::new(0),
                },
                Some(SlotIdx::new(3)),
                Some(StepIdx::new(id.saturating_add(1))),
            ));
        }
        let id = u16::try_from(nodes.len()).map_err(|error| error.to_string())?;
        nodes.push(node(
            StepIdx::new(id),
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        ));
        BoundednessPolicy::DEFAULT
            .validate(&whole(&nodes)?)
            .err()
            .ok_or_else(|| "accepted".to_owned())
    };
    let cost = |actual| BudgetError::CostUnitsExceeded {
        actual,
        limit: 100_000,
    };
    ensure_equal(refused(false)?, cost(100_004))?;
    ensure_equal(refused(true)?, cost(100_008))
}

/// The body of these three lies behind them, so no walk along forward edges reaches it.
#[test]
fn a_body_behind_its_control_is_counted() -> Result<(), String> {
    let (s, v) = (StepIdx::new, SlotIdx::new);
    let controls = [
        CompiledNodeKind::RetryCheck {
            policy_slot: v(2),
            body: s(4),
            exhausted: s(6),
        },
        CompiledNodeKind::CollectPage {
            collector_slot: v(2),
            body: s(4),
            done: s(6),
        },
        CompiledNodeKind::RepeatAttempt {
            attempt_slot: v(2),
            body: s(4),
            done: s(6),
        },
    ];
    for control in controls {
        let mut nodes = action_in_for_each(5, 0);
        *nodes.get_mut(3).ok_or("missing join")? = node(
            s(3),
            CompiledNodeKind::ForEachJoin { output: v(2) },
            Some(v(4)),
            Some(s(4)),
        );
        nodes.push(node(
            s(4),
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: v(0),
            },
            Some(v(3)),
            Some(s(5)),
        ));
        nodes.push(node(s(5), control, None, None));
        nodes.push(node(
            s(6),
            CompiledNodeKind::Finish { result: v(4) },
            None,
            None,
        ));
        let budget = whole(&nodes)?;
        ensure_equal(budget.max_action_tickets, 6)?;
        ensure_equal(budget.max_cost_units, 24)?;
    }
    Ok(())
}

/// The limits of every admission record of `specs/tla/LoopLimits.tla` under its ceiling.
#[test]
fn loop_limits_replay_tlc_ceilings() -> Result<(), Box<dyn std::error::Error>> {
    use crate::budget::older_limits::{ActionLimits, actions, held};
    let limits = |tickets: u32, cost: u32| ActionLimits {
        tickets,
        cost: cost.into(),
    };
    let rows = include_str!("../../../../vb_runtime/tests/fixtures/loop_limits.txt");
    let mut replayed = 0;
    for row in rows.lines() {
        let fields = row
            .split('|')
            .take(5)
            .map(str::parse)
            .collect::<Result<Vec<u32>, _>>()?;
        let [passes, tickets, cost, held_tickets, held_cost] =
            fields.try_into().map_err(|_| "short row")?;
        let once = limits(1, 4);
        let plan = held(once, limits(passes, passes * 4), limits(5, 5));
        check_assert_eq!(plan, limits(passes.min(5), (passes * 4).min(5)), "{row}");
        check_assert_eq!(
            actions(limits(tickets, cost), once, plan),
            limits(held_tickets, held_cost),
            "{row}"
        );
        replayed += 1;
    }
    check_assert_eq!(replayed, 336);
    Ok(())
}

#[test]
fn retry_reservation_scales_only_action_passes() -> Result<(), String> {
    // Start, three passes (Do, Copy, Copy, Next), Finish. Three extra attempts per Do.
    let budget = whole(&action_in_for_each(3, 2))?;
    ensure_equal(budget.max_total_steps, 14)?;
    ensure_equal(budget.max_transitions, 56)?;
    ensure_equal(budget.max_trace_events, 23)?;
    ensure_equal(budget.max_journal_bytes_total, 23 * 1_048_576)
}
