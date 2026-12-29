//! Both workflows wait on action zero at step zero on the same shard.
//! Different retry limits make returning the wrong reservation observable.
use super::*;

fn submit_peer(
    r: &mut Runtime,
    journal: &VolatileRuntimeJournal,
    abi: WorkflowDigest,
) -> Result<ActionTicket> {
    let run = RunId::new(74);
    let mut parts = workflow()?.to_parts();
    parts.digest = WorkflowDigest::from_bytes([6; 32]);
    parts.resource_contract.max_retry_attempts = 1;
    r.submit_direct_with_inputs_grants_and_contracts(
        run,
        CompiledWorkflow::try_from_parts(parts)?,
        Box::new([(SlotIdx::ZERO, SlotValue::I64(6))]),
        CapabilitySet::empty(),
        Box::new([contract()?]),
    )?;
    // Enqueue reserves the peer's cost. Dispatch installs its shard budget.
    compare(r.global_cost_usage(), 6)?;
    compare(r.shard_status(0)?.active_usage.max_cost_units, 4)?;
    compare(r.tick_all(), Ok(true))?;
    let ticket = r
        .lookup_pending_action_ticket(run, 0)
        .ok_or("missing peer ticket")?;
    compare(
        (ticket.run, ticket.step, ticket.action, ticket.fencing_token),
        (run, StepIdx::ZERO, ActionId::new(0), 2),
    )?;
    compare(
        journal.snapshot()?.last(),
        Some(&J::ActionScheduledTicket {
            ticket,
            input: SlotIdx::ZERO,
            output: SlotIdx::new(1),
            action_abi_digest: abi,
        }),
    )?;
    compare(
        r.drain_trace(),
        vec![
            T::RunSubmitted { run },
            T::StepStarted {
                run,
                step: StepIdx::ZERO,
            },
            T::ActionScheduled {
                run,
                step: StepIdx::ZERO,
            },
        ],
    )?;
    Ok(ticket)
}

enum Event {
    Command(ActionTicket, bool),
    Tick,
}

fn schedule(
    first: ActionTicket,
    second: ActionTicket,
    cancel_first: bool,
) -> std::result::Result<Vec<Decision<Event>>, driver::Error> {
    let mut driver = Driver::new(Clock::new(None));
    for now in 0..=4 {
        driver.schedule(now, 4, Event::Tick)?;
    }
    let wrong_fence = ActionTicket {
        fencing_token: first.fencing_token,
        ..second
    };
    driver.schedule(0, 3, Event::Command(second, !cancel_first))?;
    driver.schedule(0, 2, Event::Command(wrong_fence, false))?;
    driver.schedule(0, 1, Event::Command(first, false))?;
    driver.schedule(0, 0, Event::Command(first, cancel_first))?;
    let mut decisions = Vec::new();
    driver.run(9, |_, row| {
        decisions.push(row);
        Ok(())
    })?;
    Ok(decisions)
}

fn check_live(
    r: &Runtime,
    tickets: [ActionTicket; 2],
    live: &[ActionTicket],
    depth: usize,
) -> Result {
    let status = r.shard_status(0)?;
    compare(
        (
            status.active_runs,
            status.command_queue_depth,
            status.trace_dropped,
        ),
        (live.len(), depth, 0),
    )?;
    let mut cost = 0u64;
    let mut expected = Vec::new();
    for (ticket, (digest, charge)) in tickets.into_iter().zip([(5, 4), (6, 2)]) {
        let pending = live.contains(&ticket);
        compare(
            r.lookup_pending_action_ticket(ticket.run, 0),
            pending.then_some(ticket),
        )?;
        if pending {
            expected.push((ticket.run, WorkflowDigest::from_bytes([digest; 32])));
            cost = cost.checked_add(charge).ok_or("cost overflow")?;
        }
    }
    let actual: Vec<_> = r
        .list_active_runs(4, None)
        .into_iter()
        .map(|s| (s.run_id, s.workflow))
        .collect();
    compare(actual, expected)?;
    compare(
        status.active_usage.max_active_runs,
        u64::try_from(live.len())?,
    )?;
    compare(status.active_usage.max_cost_units, cost)?;
    compare(r.global_cost_usage(), cost)?;
    if live.is_empty() {
        compare(status.active_usage, AggregateResourceUsage::default())?;
    }
    Ok(())
}

fn history(peer_first: bool, cancel_first: bool) -> Result<Vec<u8>> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let (mut r, a, abi) = submit(&journal, RunId::new(73))?;
    let b = submit_peer(&mut r, &journal, abi)?;
    let (first, second) = if peer_first { (b, a) } else { (a, b) };
    let survivor = r.inspect_run_state(second.run)?.clone();
    let prefix = journal.snapshot()?;
    let mut expected = prefix.clone();
    let mut ticks = 0..=4;
    let mut depth = 0usize;
    let decisions = schedule(first, second, cancel_first).map_err(|e| format!("schedule {e:?}"))?;
    check_live(&r, [a, b], &[a, b], depth)?;
    for row in decisions {
        let now = row.clock.elapsed();
        if let Event::Command(ticket, cancel) = row.event {
            compare(now, 0)?;
            let result = enqueue(&mut r, ticket, cancel);
            if row.rank == 2 {
                // A foreign fence cannot consume a queue slot, even while both
                // runs are active and the valid peer delivery is still due.
                compare(ticket.run, second.run)?;
                compare(ticket.fencing_token, first.fencing_token)?;
                compare(
                    result,
                    Err(RuntimeError::StaleFencingToken {
                        incoming: first.fencing_token,
                    }),
                )?;
            } else {
                result?;
                depth = depth.checked_add(1).ok_or("depth overflow")?;
            }
            check_live(&r, [a, b], &[a, b], depth)?;
            compare(r.inspect_run_state(second.run)?, &survivor)?;
            compare(&journal.snapshot()?, &prefix)?;
            compare(r.drain_trace(), Vec::new())?;
            continue;
        }
        compare(Some(now), ticks.next())?;
        let result = match now {
            1 => Err(RuntimeError::RunNotFound),
            _ => Ok(true),
        };
        compare(r.tick_all(), result).map_err(|e| format!("tick {now} {e}"))?;
        let (events, trace) = match now {
            0 => consequences(first, cancel_first, abi),
            2 => consequences(second, !cancel_first, abi),
            _ => (Vec::new(), Vec::new()),
        };
        expected.extend(events);
        compare(&journal.snapshot()?, &expected)?;
        compare(r.drain_trace(), trace)?;
        let counts = r.counters_snapshot();
        let observed = (
            counts.runs_submitted,
            counts.runs_completed,
            counts.runs_failed,
            counts.steps_executed,
        );
        if now < 2 {
            compare(r.inspect_run_state(second.run)?, &survivor)
                .map_err(|e| format!("surviving run changed at tick {now} {e}"))?;
            check_live(
                &r,
                [a, b],
                &[second],
                usize::try_from(2u64.checked_sub(now).ok_or("depth")?)?,
            )?;
            compare(
                observed,
                if cancel_first {
                    (2, 0, 1, 0)
                } else {
                    (2, 1, 0, 2)
                },
            )?;
        } else {
            check_live(&r, [a, b], &[], 0)?;
            compare(observed, (2, 1, 1, 2))?;
        }
    }
    compare(ticks.next(), None)?;
    let observed = journal.snapshot()?;
    Ok(postcard::to_allocvec(
        observed.get(prefix.len()..).ok_or("journal shrank")?,
    )?)
}

#[test]
fn interleaved_workflows_preserve_ticket_and_reservation_ownership() -> Result {
    for peer_first in [false, true] {
        for cancel_first in [false, true] {
            let run = || {
                history(peer_first, cancel_first)
                    .map_err(|e| format!("peer_first={peer_first} cancel_first={cancel_first} {e}"))
            };
            compare(run()?, run()?)?;
        }
    }
    Ok(())
}
