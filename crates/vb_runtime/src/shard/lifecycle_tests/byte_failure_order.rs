// VB-161: refuse the terminal reservation after checkout, so a checkout
// refusal cannot mask a premature RunFailed append.
fn refuse_byte_failure_slot(server: &mut Server) -> Check {
    let prior = server.db.events_for_run_full(RUN)?;
    let shard = server.runtime.shard_for_test(RUN)?;
    let before = live(shard, RUN);
    let state = shard.take_run_state(RUN)?;
    let capacity = std::mem::replace(&mut shard.max_active_runs, 0);
    let applied = shard.fail_run_on_journal_budget(RUN, state.clone(), Vec::new());
    shard.max_active_runs = capacity;
    let refused = RuntimeError::ActiveRunCapacityExceeded { capacity: 0 };
    assert_eq!(shard.after_drive(RUN, state, applied), Err(refused));
    power::assert_synced(&server.db)?;
    assert_eq!(server.db.events_for_run_full(RUN)?, prior);
    let offered = server.port.offered.lock().map_err(|_| "offered")?;
    assert!(offered.is_empty());
    assert_eq!(live(shard, RUN), before);
    assert_eq!(held(&mut server.runtime)?, "ready|---$");
    Ok(())
}

#[test]
fn byte_failure_reserves_before_run_failed_and_retries_once() -> Check {
    with_test_time(std::time::Instant::now(), Some(1_000), || -> Check {
        let mut server = admitted("finish")?;
        limit(&mut server, "finish", "over")?;
        refuse_byte_failure_slot(&mut server)?;
        assert_eq!(drive(&mut server, true)?, "Refused|F||ready|---$");
        assert_eq!(drive(&mut server, false)?, "Ok|F|F|gone|----");
        let mut reopened = restart(server, "finish")?;
        assert_eq!(stored_codes(&reopened.db.events_for_run_full(RUN)?), "F");
        assert_eq!(held(&mut reopened.runtime)?, "gone|----");
        Ok(())
    })
}

#[test]
fn byte_failure_refusals_leave_resumable_history() -> Check {
    with_test_time(std::time::Instant::now(), Some(1_000), || -> Check {
        for refuse_append in [false, true] {
            let mut server = admitted("finish")?;
            limit(&mut server, "finish", "over")?;
            refuse_byte_failure_slot(&mut server)?;
            if refuse_append {
                assert_eq!(drive(&mut server, true)?, "Refused|F||ready|---$");
            }
            let mut reopened = restart(server, "finish")?;
            assert_eq!(stored_codes(&reopened.db.events_for_run_full(RUN)?), "");
            assert_eq!(held(&mut reopened.runtime)?, "ready|---$");
        }
        Ok(())
    })
}
