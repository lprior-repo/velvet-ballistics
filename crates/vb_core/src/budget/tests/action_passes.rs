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
            .or_else(|error| match error {
                BudgetError::CostUnitsExceeded { .. } => Ok(()),
                other => Err(other.to_string()),
            })?;
        let cap = u64::from(budget.max_steps_executable);
        if cap < budget.max_total_steps {
            return Err(format!("needs {} of {cap} steps", budget.max_total_steps));
        }
        ensure_equal(cap, budget.max_total_steps.max(32_768))?;
    }
    Ok(())
}
