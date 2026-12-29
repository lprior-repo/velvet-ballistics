// A serialized pause may be older than the last gate decision. Reopen the
// strict journal for every prefix/end pair, including an empty suffix.
fn install(world: &mut World, key: vb_storage::EventSeq) -> Check {
    let max_bytes = image::MAX_IMAGE_BYTES;
    let mut report = CheckpointReport::default();
    let runtime = &mut world.runtime;
    let full =
        runtime.recover_stored_product_with_checkpoint(RUN, CheckpointStartup::Off, &mut report)?;
    check_condition!(full.is_resumable());
    let shadow = runtime.recover_stored_product_with_checkpoint(
        RUN,
        CheckpointStartup::Shadow { max_bytes },
        &mut report,
    )?;
    check_assert_eq!(shadow, full);
    check_assert_eq!(
        report,
        CheckpointReport {
            selected: Some(key),
            shadow_match: Some(true),
            rejected: vec![]
        }
    );
    let on = CheckpointStartup::On { max_bytes };
    check_assert_eq!(
        runtime.recover_stored_product_with_checkpoint(RUN, on, &mut report)?,
        full
    );
    runtime.recover_stored_run_with_checkpoint(RUN, on, &mut report)?;
    check_assert_eq!(
        report,
        CheckpointReport {
            selected: Some(key),
            ..Default::default()
        }
    );
    Ok(())
}

fn restart(live: &World, plan: &CompiledWorkflow, rows: &[J], cut: usize) -> Check<World> {
    let inputs = live.db.run_inputs(RUN)?.ok_or("run inputs")?;
    let saved = restarted(plan, rows, &inputs, live.clock)?;
    let pause = timed(saved.clock, || {
        saved.runtime.image_of_rows(RUN, &rows[..cut])
    })?
    .ok_or("no gate image")?;
    let key = pause.covers().last;
    check_assert_eq!(key, rows[cut - 1].seq());
    saved.db.put_checkpoint(RUN, key, &pause.store()?)?;
    saved.db.persist_strict()?;
    let mut fresh = reopen_checkpoint(saved)?;
    timed(fresh.clock, || install(&mut fresh, key))?;
    // Installation drives an unblocked run for one step. Only an open gate
    // must keep the pre-install cursor and journal unchanged.
    if live.runtime.shards[0].open_gate_for(RUN).is_some() {
        check_assert_eq!(fresh.db.events_for_run_full(RUN)?, rows);
        check_assert_eq!(
            fresh.runtime.shards[0].journal_sequence_for(RUN),
            live.runtime.shards[0].journal_sequence_for(RUN)
        );
    }
    let installed = &fresh.runtime.shards[0];
    let expected = &live.runtime.shards[0];
    check_assert_eq!(installed.bound_open_gates, expected.bound_open_gates);
    Ok(fresh)
}

fn reference(live: &World, plan: &CompiledWorkflow, rows: &[J]) -> Check<World> {
    let inputs = live.db.run_inputs(RUN)?.ok_or("run inputs")?;
    let mut full = restarted(plan, rows, &inputs, live.clock)?;
    timed(full.clock, || full.runtime.recover_stored_run(RUN))?;
    Ok(full)
}

fn installed_equal(fresh: &World, full: &World) -> Check {
    check_assert_eq!(parts(fresh), parts(full));
    check_assert_eq!(
        fresh.runtime.shards[0].journal_sequence_for(RUN),
        full.runtime.shards[0].journal_sequence_for(RUN)
    );
    check_assert_eq!(
        fresh.db.events_for_run_full(RUN)?,
        full.db.events_for_run_full(RUN)?
    );
    Ok(())
}

fn matrix(case: Case) -> Check {
    install_deterministic_time_source_for_test(DeterministicTimeSource::new(1_000));
    let plan = load(case.hex)?;
    let mut live = submitted(&plan)?;
    let mut cuts = Vec::new();
    let mut following = Vec::new();
    // Seed, open, delegate, ask for evidence, approve, open again, approve.
    for (n, id) in [None, Some(7), Some(7), Some(7), None, Some(8), None]
        .into_iter()
        .enumerate()
    {
        scripted_turn(&mut live, &plan, case, n)?;
        check_assert_eq!(
            live.runtime.shards[0].open_gate_for(RUN),
            id.map(gate::GateId::new)
        );
        let rows = live.db.events_for_run_full(RUN)?;
        check_condition!(cuts.last().is_none_or(|last| *last < rows.len()));
        cuts.push(rows.len());
        let full = reference(&live, &plan, &rows)?;
        for next in following.drain(..) {
            check_assert_eq!(next, rows);
        }
        for &cut in &cuts {
            let mut fresh = restart(&live, &plan, &rows, cut)
                .map_err(|e| format!("{} turn {n} cut {cut}: {e}", case.name))?;
            installed_equal(&fresh, &full)?;
            if id.is_some() {
                scripted_turn(&mut fresh, &plan, case, n + 1)?;
                let next = fresh.db.events_for_run_full(RUN)?;
                check_condition!(next.len() > rows.len());
                following.push(next);
            }
        }
    }
    Ok(())
}

#[test]
fn persisted_gate_wait() -> Check {
    matrix(find("gates_in_wait")?)
}
#[test]
fn persisted_gate_loop() -> Check {
    matrix(find("gates_in_loop")?)
}

fn choose(
    world: &mut World,
    id: gate::GateId,
    who: &str,
    choice: Option<gate::GateDecision>,
) -> Check {
    use gate::GateDecision as D;
    if choice.is_none() {
        world.clock.0 += Duration::from_millis(3_600_001);
        world.clock.1 += 3_600_001;
    }
    timed(world.clock, || -> Check {
        if let Some(decision) = choice {
            let input = gate::GateDecisionInput {
                gate: id,
                decision,
                approver: person(who)?,
                approver_role: role()?,
                requester: person("asks")?,
                reason: Some("seen".to_owned()),
                evidence_shown: true,
                evidence_bundle_digest: mark(1),
                delegated_to: (decision == D::Delegate)
                    .then(|| person("other"))
                    .transpose()?,
                break_glass_justification: (decision == D::BreakGlass)
                    .then(|| "emergency override".to_owned()),
                decided_at_ms: world.clock.1,
            };
            world.runtime.submit_bound_gate_decision(RUN, input)?;
        } else {
            world.runtime.escalate_bound_gate(RUN, id, world.clock.1)?;
        }
        world.runtime.tick_all()?;
        Ok(())
    })
}

fn check_choice(
    world: &World,
    start: usize,
    id: gate::GateId,
    expected: gate::GateOutcome,
) -> Check {
    use gate::GateOutcome as O;
    let rows = world.db.events_for_run_full(RUN)?;
    let Some(J::GateDecisionBoundEvent { record, .. }) = rows.get(start) else {
        return Err("decision not journaled at the recovered cursor".into());
    };
    check_assert_eq!(record.record.gate, id);
    check_assert_eq!(record.record.outcome, expected);
    check_assert_eq!(
        record.bound_receipt.is_some(),
        matches!(expected, O::Approved | O::BreakGlassApproved)
    );
    let open = matches!(expected, O::MoreEvidenceRequested | O::Delegated);
    check_assert_eq!(
        world.runtime.shards[0].open_gate_for(RUN),
        open.then_some(id)
    );
    let failed = matches!(expected, O::Denied | O::Escalated);
    check_assert_eq!(
        matches!(rows.get(start + 1), Some(J::RunFailedEvent { .. })),
        failed
    );
    Ok(())
}

#[test]
fn persisted_gate_choices() -> Check {
    use gate::{GateDecision as D, GateOutcome as O};
    let case = find("gates_in_wait")?;
    let plan = load(case.hex)?;
    let mut live = checkpoint_wait()?;
    let seed = live.db.events_for_run_full(RUN)?.len();
    for n in 1..=5 {
        scripted_turn(&mut live, &plan, case, n)?;
        if n == 4 {
            continue;
        }
        let rows = live.db.events_for_run_full(RUN)?;
        let id = gate::GateId::new(if n == 5 { 8 } else { 7 });
        let who = if matches!(n, 2 | 3) {
            "delegate"
        } else {
            "approves"
        };
        for (decision, outcome) in [
            (Some(D::Approve), O::Approved),
            (Some(D::BreakGlass), O::BreakGlassApproved),
            (Some(D::Deny), O::Denied),
            (Some(D::Delegate), O::Delegated),
            (Some(D::RequestMoreEvidence), O::MoreEvidenceRequested),
            (None, O::Escalated),
        ] {
            let mut fresh = restart(&live, &plan, &rows, seed)?;
            choose(&mut fresh, id, who, decision)
                .map_err(|e| format!("turn {n} {outcome:?}: {e}"))?;
            check_choice(&fresh, rows.len(), id, outcome)?;
        }
    }
    Ok(())
}
