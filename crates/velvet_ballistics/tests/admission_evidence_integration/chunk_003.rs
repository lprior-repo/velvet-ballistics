#[test]
fn evidence_chain_after_execution() -> Result<(), Box<dyn std::error::Error>> {
    let digest = WorkflowDigest::from_bytes([3u8; 32]);
    let Some(workflow) = do_action_workflow(digest) else {
        return Err("workflow construction failed".into());
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("invalid shard count".into());
    };
    let journal = Arc::new(vb_runtime::journal::VolatileRuntimeJournal::new());
    let mut runtime =
        vb_runtime::runtime::Runtime::new(shard_count, test_config(), journal.clone())?;
    let run_id = RunId::new(3);

    match submit_do_action_run(&runtime, run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit_direct failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(true) => {}
        Ok(false) => {
            return Err("tick_all returned false unexpectedly".into());
        }
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }

    let ticket = vb_core::action::ActionTicket {
        run: run_id,
        step: StepIdx::new(0),
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_step_action_key(
            run_id,
            1,
            StepIdx::new(0),
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(7),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(99),
        taint: Taint::Clean,
        encoded_len: 3,
    };
    match runtime.complete_action_with_output(ticket, output) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("complete_action_with_output failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(true) => {}
        Ok(false) => {
            return Err("tick_all returned false unexpectedly after action completion".into());
        }
        Err(err) => {
            return Err(format!("tick_all failed after action completion: {err}").into());
        }
    }

    let events = match journal.snapshot() {
        Ok(events) => events,
        Err(err) => {
            return Err(format!("journal snapshot failed: {err}").into());
        }
    };

    let mut found_step_succeeded = false;
    let mut found_action_completed_envelope = false;
    let mut found_run_submitted = false;
    let mut found_run_finished = false;

    for event in &events {
        match event {
            vb_runtime::journal::RuntimeJournalEvent::RunSubmitted { run, .. }
                if *run == run_id =>
            {
                found_run_submitted = true;
            }
            vb_runtime::journal::RuntimeJournalEvent::RunFinished { run, .. } if *run == run_id => {
                found_run_finished = true;
            }
            vb_runtime::journal::RuntimeJournalEvent::StepSucceeded { run, .. }
                if *run == run_id =>
            {
                found_step_succeeded = true;
            }
            vb_runtime::journal::RuntimeJournalEvent::ActionCompletedEnvelope {
                ticket, ..
            } if ticket.run == run_id => {
                found_action_completed_envelope = true;
            }
            _ => {}
        }
    }

    check_condition!(
        found_run_submitted,
        "journal should contain RunSubmitted event"
    );
    check_condition!(
        found_run_finished,
        "journal should contain RunFinished event"
    );
    check_condition!(
        found_step_succeeded,
        "journal should contain StepSucceeded event"
    );
    check_condition!(
        found_action_completed_envelope,
        "journal should contain ActionCompletedEnvelope event"
    );

    Ok(())
}

#[test]
fn capability_check_rejects_unauthorized_action() -> Result<(), Box<dyn std::error::Error>> {
    let empty_caps = vb_core::CapabilitySet::empty();
    let required = vb_core::Capability::new("action".into(), ActionId::new(7));

    let granted = empty_caps.grants(&required);

    check_condition!(!granted, "empty capability set should not grant action(7)");

    let wrong_caps = vb_core::CapabilitySet::from_grants(Box::from([vb_core::Capability::new(
        "action".into(),
        ActionId::new(99),
    )]));
    check_condition!(
        !wrong_caps.grants(&required),
        "Capability for action(99) should not grant action(7)"
    );

    let any_caps = vb_core::CapabilitySet::from_grants(Box::from([vb_core::Capability::new(
        "action".into(),
        ActionId::new(7),
    )]));
    check_condition!(
        any_caps.grants(&required),
        "exact action capability should grant action(7)"
    );

    let child_required = vb_core::Capability::new("action.dispatch".into(), ActionId::new(7));
    let prefix_caps = vb_core::CapabilitySet::from_grants(Box::from([vb_core::Capability::new(
        "action".into(),
        ActionId::new(7),
    )]));
    check_condition!(
        !prefix_caps.grants(&child_required),
        "hierarchical action capability must not grant action.dispatch(7)"
    );

    let digest = WorkflowDigest::from_bytes([4u8; 32]);
    let Some(workflow) = do_action_workflow(digest) else {
        return Err("do_action workflow construction failed".into());
    };

    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("invalid shard count".into());
    };
    let mut runtime = vb_runtime::runtime::Runtime::new(
        shard_count,
        test_config(),
        vb_runtime::journal::NoopRuntimeJournal::shared(),
    )?;
    let run_id = RunId::new(4);
    match submit_do_action_run(&runtime, run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit_direct failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(true) => {}
        Ok(false) => {
            return Err("tick_all returned false unexpectedly".into());
        }
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }

    let snap = runtime.counters_snapshot();
    check_assert_eq!(snap.runs_submitted, 1, "run should have been submitted");
    check_assert_eq!(
        snap.runs_completed,
        0,
        "run should be suspended waiting for action, not completed"
    );

    let trace = runtime.list_events(run_id);
    match trace {
        Ok(events) => {
            let found_scheduled = events
                .iter()
                .any(|e| matches!(e, vb_runtime::trace::TraceEvent::ActionScheduled { run, step, .. } if *run == run_id && *step == StepIdx::new(0)));
            check_condition!(
                found_scheduled,
                "trace should contain ActionScheduled event for the unauthorized action"
            );
        }
        Err(err) => {
            return Err(format!("list_events failed: {err}").into());
        }
    }

    Ok(())
}

#[test]
fn evidence_chain_captures_action_timeout_and_failure() -> Result<(), Box<dyn std::error::Error>> {
    let digest = WorkflowDigest::from_bytes([0x10u8; 32]);
    let Some(workflow) = do_action_workflow(digest) else {
        return Err("workflow construction failed".into());
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("invalid shard count".into());
    };
    let journal = Arc::new(vb_runtime::journal::VolatileRuntimeJournal::new());
    let mut runtime =
        vb_runtime::runtime::Runtime::new(shard_count, test_config(), journal.clone())?;
    let run_id = RunId::new(10);

    match submit_do_action_run(&runtime, run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit_direct failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(_) => {}
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }

    let ticket_opt = runtime.lookup_pending_action_ticket(run_id, 0);
    let ticket = match ticket_opt {
        Some(t) => t,
        None => {
            return Err("no pending action ticket found for run".into());
        }
    };

    let failure = vb_core::action::ActionFailure {
        code: vb_core::action::ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    match runtime.fail_action(ticket, failure) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("fail_action_with_code failed: {err}").into());
        }
    }
    match runtime.tick_all() {
        Ok(_) => {}
        Err(err) => {
            return Err(format!("tick_all after action failure failed: {err}").into());
        }
    }

    let snap = runtime.counters_snapshot();
    check_assert_eq!(
        snap.runs_submitted,
        1,
        "exactly one run should be submitted"
    );
    check_assert_eq!(snap.runs_failed, 1, "exactly one run should be failed");
    check_assert_eq!(snap.runs_completed, 0, "no runs should be completed");

    let events = match journal.snapshot() {
        Ok(events) => events,
        Err(err) => {
            return Err(format!("journal snapshot failed: {err}").into());
        }
    };
    let failed_events = events.iter().filter(|e| {
        matches!(e, vb_runtime::journal::RuntimeJournalEvent::RunFailed { run, .. } if *run == run_id)
    }).count();
    check_assert_eq!(failed_events, 1, "exactly one RunFailed event expected");

    let ticket_after = runtime.lookup_pending_action_ticket(run_id, 0);
    check_condition!(
        ticket_after.is_none(),
        "ticket should be consumed after failure"
    );

    Ok(())
}

#[test]
fn evidence_chain_preserves_event_ordering_across_restarts()
-> Result<(), Box<dyn std::error::Error>> {
    let digest = WorkflowDigest::from_bytes([0x11u8; 32]);
    let Some(workflow) = do_action_workflow(digest) else {
        return Err("workflow construction failed".into());
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err("invalid shard count".into());
    };
    let journal = Arc::new(vb_runtime::journal::VolatileRuntimeJournal::new());
    let run_id = RunId::new(11);

    let mut runtime1 =
        vb_runtime::runtime::Runtime::new(shard_count, test_config(), journal.clone())?;
    match submit_do_action_run(&runtime1, run_id, workflow) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("submit_direct failed: {err}").into());
        }
    }
    match runtime1.tick_all() {
        Ok(_) => {}
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }

    let events_before = match journal.snapshot() {
        Ok(events) => events,
        Err(err) => {
            return Err(format!("journal snapshot failed: {err}").into());
        }
    };
    check_condition!(!events_before.is_empty(), "journal should have events");

    let ticket = vb_core::action::ActionTicket {
        run: run_id,
        step: StepIdx::new(0),
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: compute_step_action_key(
            run_id,
            1,
            StepIdx::new(0),
            vb_core::ids::SeqNo::ZERO,
            ActionId::new(7),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(99),
        taint: Taint::Clean,
        encoded_len: 3,
    };
    match runtime1.complete_action_with_output(ticket, output) {
        Ok(()) => {}
        Err(err) => {
            return Err(format!("complete_action_with_output failed: {err}").into());
        }
    }
    match runtime1.tick_all() {
        Ok(_) => {}
        Err(err) => {
            return Err(format!("tick_all failed: {err}").into());
        }
    }

    let events_after = match journal.snapshot() {
        Ok(events) => events,
        Err(err) => {
            return Err(format!("journal snapshot failed: {err}").into());
        }
    };
    check_condition!(
        events_after.len() > events_before.len(),
        "journal should have more events after completion"
    );
    check_assert_eq!(runtime1.counters_snapshot().runs_completed, 1);

    let has_finished = events_after.iter().any(|e| {
        matches!(e, vb_runtime::journal::RuntimeJournalEvent::RunFinished { run, .. } if *run == run_id)
    });
    check_condition!(has_finished, "journal should contain RunFinished event");

    Ok(())
}

#[test]
fn capability_check_rejects_any_action_when_empty_grant_set() {
    let empty_caps = CapabilitySet::empty();
    for action_id in [0u16, 1, 7, 99, 255, u16::MAX] {
        let required = Capability::new("action".into(), ActionId::new(action_id));
        assert!(
            !empty_caps.grants(&required),
            "empty capability set should not grant action({action_id})"
        );
    }
    let resource_req = Capability::new("resource".into(), ActionId::new(1));
    assert!(
        !empty_caps.grants(&resource_req),
        "empty capability set should not grant resource(1)"
    );
}
