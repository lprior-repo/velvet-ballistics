/// A loop, an action, or an action that its control sends the run back to.
#[derive(Debug, Clone)]
enum Part {
    Action,
    Retried(u8),
    Loop(u8, u16, Vec<Part>),
}

fn part() -> impl proptest::strategy::Strategy<Value = Part> {
    use proptest::prelude::*;
    let leaf = prop_oneof![
        3 => Just(Part::Action),
        1 => (0_u8..3).prop_map(Part::Retried),
    ];
    leaf.prop_recursive(3, 12, 3, |inner| {
        (0_u8..3, 1_u16..400, prop::collection::vec(inner, 1..4))
            .prop_map(|(kind, limit, body)| Part::Loop(kind, limit, body))
    })
}

/// Appends the steps of `parts` and gives the actions that a run of them can issue.
fn lower(
    parts: &[Part],
    nodes: &mut Vec<CompiledNode>,
) -> Result<u64, proptest::test_runner::TestCaseError> {
    let (s, v) = (StepIdx::new, SlotIdx::new);
    let id = |nodes: &Vec<CompiledNode>| u16::try_from(nodes.len()).unwrap_or(u16::MAX);
    let mut issued = 0_u64;
    for part in parts {
        let at = id(nodes);
        match part {
            Part::Action | Part::Retried(_) => {
                let action = CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: v(0),
                };
                nodes.push(node(s(at), action, Some(v(1)), Some(s(at.strict_add(1)))));
                issued = issued.strict_add(1);
                let (body, done) = (s(at), s(at.strict_add(2)));
                let control = match part {
                    Part::Retried(0) => CompiledNodeKind::RetryCheck {
                        policy_slot: v(2),
                        body,
                        exhausted: done,
                    },
                    Part::Retried(1) => CompiledNodeKind::CollectPage {
                        collector_slot: v(2),
                        body,
                        done,
                    },
                    Part::Retried(_) => CompiledNodeKind::RepeatAttempt {
                        attempt_slot: v(2),
                        body,
                        done,
                    },
                    _ => continue,
                };
                nodes.push(node(s(at.strict_add(1)), control, None, None));
            }
            Part::Loop(kind, limit, body) => {
                nodes.push(node(
                    s(at),
                    CompiledNodeKind::Nop,
                    Some(v(at.strict_add(3))),
                    None,
                ));
                issued = issued.strict_add(u64::from(*limit).strict_mul(lower(body, nodes)?));
                let (end, first, done) =
                    (id(nodes), s(at.strict_add(1)), s(id(nodes).strict_add(1)));
                let iterator_slot = v(at.strict_add(3));
                let (start, control, next) = match kind {
                    0 => (
                        CompiledNodeKind::ForEachStart {
                            input: v(0),
                            item_slot: v(1),
                            limit: u32::from(*limit).into(),
                            body: first,
                            done,
                        },
                        CompiledNodeKind::ForEachNext {
                            iterator_slot,
                            body: first,
                            done,
                        },
                        None,
                    ),
                    1 => (
                        CompiledNodeKind::CollectStart {
                            source: v(0),
                            limit: u32::from(*limit).into(),
                            page_size: 1,
                            body: first,
                            done,
                        },
                        CompiledNodeKind::CollectNext {
                            collector_slot: iterator_slot,
                            body: first,
                            done,
                        },
                        None,
                    ),
                    _ => (
                        CompiledNodeKind::RepeatStart {
                            max_attempts: (*limit).into(),
                            body: first,
                            done,
                        },
                        CompiledNodeKind::RepeatCheck {
                            attempt_slot: iterator_slot,
                            done,
                        },
                        Some(first),
                    ),
                };
                nodes
                    .get_mut(usize::from(at))
                    .ok_or_else(|| {
                        proptest::test_runner::TestCaseError::fail("missing loop start")
                    })?
                    .kind = start;
                nodes.push(node(s(end), control, None, next));
            }
        }
    }
    Ok(issued)
}

/// What the older release computed: the same dimensions, with each action step counted once.
fn older(nodes: &[CompiledNode]) -> Result<WholeWorkflowBudget, String> {
    let is_action = |node: &&CompiledNode| matches!(node.kind, CompiledNodeKind::Do { .. });
    let actions = nodes.iter().filter(is_action).count();
    let without = nodes
        .iter()
        .cloned()
        .map(|mut node| {
            if is_action(&&node) {
                node.kind = CompiledNodeKind::Nop;
            }
            node
        })
        .collect::<Vec<_>>();
    let mut budget = whole(&without)?;
    budget.max_action_tickets = u32::try_from(actions).map_err(|error| error.to_string())?;
    budget.max_cost_units = u64::from(budget.max_action_tickets) * 4;
    BoundednessPolicy::DEFAULT
        .validate(&budget)
        .map_err(|error| error.to_string())?;
    Ok(budget)
}

fn arbitrary_step() -> impl proptest::strategy::Strategy<Value = (u8, u16, u16, u32)> {
    (0_u8..14, 0_u16..12, 0_u16..12, 1_u32..70_000)
}

/// Any graph that the constructor could see: forward edges, and three controls that may
/// name a body anywhere.
fn arbitrary(steps: &[(u8, u16, u16, u32)]) -> Vec<CompiledNode> {
    use CompiledNodeKind as K;
    let count = u16::try_from(steps.len()).unwrap_or(u16::MAX);
    let mut nodes = Vec::new();
    for (at, &(kind, first, second, limit)) in (0_u16..).zip(steps) {
        let left = count.strict_sub(at);
        let ahead = |jump: u16| StepIdx::new(at.strict_add(1).strict_add(jump.rem_euclid(left)));
        let (body, done) = (ahead(first.min(second)), ahead(first.max(second)));
        let anywhere = StepIdx::new(first.rem_euclid(count.strict_add(1)));
        let slot = SlotIdx::new(first);
        let kind = match kind {
            0..=3 => K::Do {
                action: ActionId::new(0),
                input: slot,
            },
            4 => K::ForEachStart {
                input: slot,
                item_slot: slot,
                limit: limit.into(),
                body,
                done,
            },
            5 => K::RepeatStart {
                max_attempts: u16::try_from((limit % 65_535).strict_add(1))
                    .unwrap_or(1)
                    .into(),
                body,
                done,
            },
            6 => K::CollectStart {
                source: slot,
                limit: limit.into(),
                page_size: 3,
                body,
                done,
            },
            7 => K::ReduceStart {
                input: slot,
                accumulator: slot,
                initial: crate::ids::ConstIdx::new(0),
                limit,
                body,
                done,
            },
            8 => K::RetryCheck {
                policy_slot: slot,
                body: anywhere,
                exhausted: done,
            },
            9 => K::CollectPage {
                collector_slot: slot,
                body: anywhere,
                done,
            },
            10 => K::RepeatAttempt {
                attempt_slot: slot,
                body: anywhere,
                done,
            },
            11 => K::ForEachNext {
                iterator_slot: slot,
                body: anywhere,
                done,
            },
            12 => K::Choose {
                branches: Box::new([ExprBranch {
                    condition: ExprIdx::new(0),
                    target: body,
                }]),
                otherwise: Some(done).into(),
            },
            _ => K::Jump { target: body },
        };
        let next = matches!(kind, K::Do { .. }).then(|| ahead(second));
        nodes.push(node(StepIdx::new(at), kind, Some(slot), next));
    }
    nodes.push(node(
        StepIdx::new(count),
        K::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    ));
    nodes
}

fn reaches_all(nodes: &[CompiledNode]) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    let mut open = vec![StepIdx::new(0)];
    while let Some(step) = open.pop() {
        let Some(node) = nodes.get(step.as_usize()).filter(|_| seen.insert(step)) else {
            continue;
        };
        crate::budget::successors::push_successor_targets(&node.kind, &mut open);
        open.extend(node.routing.next.step());
    }
    seen.len() == nodes.len()
}

fn not_below_the_older_count(nodes: &[CompiledNode]) -> proptest::test_runner::TestCaseResult {
    let Ok(before) = older(nodes) else {
        return Ok(());
    };
    let now = whole(nodes).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(BoundednessPolicy::DEFAULT.validate(&now), Ok(()));
    if reaches_all(nodes) {
        proptest::prop_assert!(now.max_action_tickets >= before.max_action_tickets);
        proptest::prop_assert!(now.max_cost_units >= before.max_cost_units);
    }
    // The old oracle replaces actions with Nops. Restore their retry headroom,
    // independently of the implementation that computes the two reservations.
    let tickets = u64::from(now.max_action_tickets);
    let trace = before
        .max_total_steps
        .strict_add(now.max_cost_units.strict_sub(tickets));
    let rest = WholeWorkflowBudget {
        max_trace_events: trace,
        max_journal_bytes_total: trace.strict_mul(1_048_576),
        max_action_tickets: now.max_action_tickets,
        max_cost_units: now.max_cost_units,
        max_parallel_in_flight: now.max_parallel_in_flight,
        ..before
    };
    proptest::prop_assert_eq!(now, rest);
    Ok(())
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(2_000))]

    #[test]
    fn a_plan_that_the_older_count_accepts_is_still_accepted(
        steps in proptest::collection::vec(arbitrary_step(), 1..10),
    ) {
        not_below_the_older_count(&arbitrary(&steps))?;
    }

    #[test]
    fn the_limit_is_what_the_passes_issue_or_the_ceiling(
        parts in proptest::collection::vec(part(), 1..4),
    ) {
        let mut nodes = Vec::new();
        let issued = lower(&parts, &mut nodes)?;
        let end = u16::try_from(nodes.len()).unwrap_or(u16::MAX);
        nodes.push(node(
            StepIdx::new(end),
            CompiledNodeKind::Finish { result: SlotIdx::new(0) },
            None,
            None,
        ));
        not_below_the_older_count(&nodes)?;
        if let Ok(budget) = whole(&nodes) {
            proptest::prop_assert_eq!(
                u64::from(budget.max_action_tickets),
                issued.min(100_000)
            );
            proptest::prop_assert_eq!(budget.max_cost_units, issued.strict_mul(4).min(100_000));
        }
    }
}
