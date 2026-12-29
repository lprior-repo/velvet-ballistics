use super::*;
use vb_core::CompiledNodeKind as K;
use vb_runtime::engine::EvidenceEvent;
use velvet_ballistics_workspace_tests::try_assert_ne;

type ResultOf<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn generated_widths_bound_live_lane_prefixes_and_match_replay() -> ResultOf {
    let serial = projection(1)?;
    ensure!(
        serial
            .to_parts()
            .nodes
            .iter()
            .any(|n| matches!(n.kind, K::ForEachStart { .. }))
    )?;
    for width in 2_u16..=6 {
        let plan = projection(width)?;
        try_assert_ne!(plan.digest(), serial.digest())?;
        let (body, end) = check_plan(&plan, width)?;
        let mut peak = 0;
        for len in 0..=4 {
            let items = [7, -3, 7, 11].get(..len).ok_or("length")?;
            let expected: Vec<i64> = items.iter().map(|v| (v + 1) * 2).collect();
            try_assert_eq!(drive(&serial, items)?, expected)?;
            try_assert_eq!(replay(&plan, items)?, expected)?;
            for budget in [1, 3, 64] {
                let events = execute(&plan, items, budget, &expected)?;
                let active = trace_peak(&events, body, end, len, width)?;
                peak = peak.max(active);
            }
        }
        eprintln!("at_once={width} observed peak={peak}");
    }
    Ok(())
}

fn check_plan(plan: &CompiledWorkflow, width: u16) -> ResultOf<(StepIdx, StepIdx)> {
    let parts = plan.to_parts();
    let (owner, body) = parts
        .nodes
        .iter()
        .find_map(|node| match node.kind {
            K::ForEachConcurrentStart {
                at_once,
                limit,
                body,
                ..
            } if at_once.get() == width && limit.get() == 4 => Some((node.id, body)),
            _ => None,
        })
        .ok_or("wrong concurrent width or source limit")?;
    let end = parts
        .nodes
        .iter()
        .find(|n| matches!(n.kind, K::ConcurrentLaneEnd {owner: id, ..} if id == owner))
        .ok_or("lane end")?;
    let requirements = plan
        .concurrent_requirements()
        .ok_or("missing frame requirements")?;
    let frames = width.min(4).checked_add(1).ok_or("frame count overflow")?;
    try_assert_eq!(requirements.frames(), frames)?;
    Ok((body, end.id))
}

fn execute(
    plan: &CompiledWorkflow,
    items: &[i64],
    budget: u64,
    expected: &[i64],
) -> ResultOf<Vec<EvidenceEvent>> {
    let mut run = vb_core::new_run_frame(RunId::new(71), plan)?;
    let mut store = ValueStore::new();
    let input = plan.input_slots().first().ok_or("input")?.slot;
    let values = items
        .iter()
        .copied()
        .map(SlotValue::I64)
        .collect::<Vec<_>>();
    run.write_slot(input, SlotValue::List(store.insert_list(values)?))?;
    let mut evidence = EvidenceCollector::new();
    let mut states = CollectStates::new();
    for _ in 0..64 {
        let signal = drive_deterministic_full(
            plan,
            &mut run,
            &mut StepBudget::new(budget),
            &mut store,
            &[],
            RetryPolicy::NEVER,
            &mut evidence,
            &mut states,
            &vb_core::CapabilitySet::empty(),
            1,
        )?;
        if let RuntimeSignal::Finished(SlotValue::List(output)) = signal {
            let wanted = expected
                .iter()
                .copied()
                .map(SlotValue::I64)
                .collect::<Vec<_>>();
            try_assert_eq!(store.list(output)?, wanted.as_slice())?;
            return Ok(evidence.drain());
        }
        try_assert_eq!(signal, RuntimeSignal::StepBudgetExhausted)?;
    }
    Err("drive did not terminate".into())
}

fn trace_peak(
    events: &[EvidenceEvent],
    body: StepIdx,
    end: StepIdx,
    len: usize,
    width: u16,
) -> ResultOf<usize> {
    let (mut started, mut completed, mut peak) = (0usize, 0usize, 0usize);
    for event in events {
        let count = match event {
            EvidenceEvent::StepStarted { step } if *step == body => &mut started,
            EvidenceEvent::StepSucceeded { step, .. } if *step == end => &mut completed,
            _ => continue,
        };
        *count = count.checked_add(1).ok_or("lane event count overflow")?;
        let active = started.checked_sub(completed).ok_or("end before body")?;
        ensure!(active <= len.min(usize::from(width)))?;
        peak = peak.max(active);
    }
    try_assert_eq!((started, completed), (len, len))?;
    Ok(peak)
}

fn projection(width: u16) -> ResultOf<CompiledWorkflow> {
    let text = source(&width.to_string())
        .replace("of: any", "of: number")
        .replace(
            "value: '$entry'}",
            r#"value: '$entry + 1'}
        - id: scale
          set: {output: doubled, value: '$picked * 2'}"#,
        );
    Ok(compile_workflow(text.as_bytes())?)
}

#[test]
fn bound_checker_rejects_excess_overlap_even_with_balanced_counts() -> ResultOf {
    let plan = projection(2)?;
    let (body, end) = check_plan(&plan, 2)?;
    let events = execute(&plan, &[1, 2, 3], 64, &[4, 6, 8])?;
    // Delay all lane completions until the three starts have been observed.
    // Total starts, ends and item count remain correct, but width two is exceeded.
    let (mut prefix, delayed): (Vec<_>, Vec<_>) = events.into_iter().partition(
        |event| !matches!(event, EvidenceEvent::StepSucceeded {step, ..} if *step == end),
    );
    prefix.extend(delayed);
    try_assert_eq!(trace_peak(&prefix, body, end, 3, 3)?, 3)?;
    ensure!(trace_peak(&prefix, body, end, 3, 2).is_err())?;
    Ok(())
}

#[test]
fn suspending_bodies_keep_serial_lowering_even_at_wider_bounds() -> ResultOf {
    for width in [2, 4, 6] {
        let text = source(&width.to_string()).replace(
            "set: {output: picked, value: '$entry'}",
            "do: {action: '0', input: '$entry'}",
        );
        let plan = compile_workflow(text.as_bytes())?;
        let parts = plan.to_parts();
        ensure!(
            parts
                .nodes
                .iter()
                .any(|n| matches!(n.kind, K::ForEachStart { .. }))
        )?;
        ensure!(parts.nodes.iter().any(|n| matches!(n.kind, K::Do { .. })))?;
        ensure!(
            !parts
                .nodes
                .iter()
                .any(|n| matches!(n.kind, K::ForEachConcurrentStart { .. }))
        )?;
    }
    Ok(())
}
