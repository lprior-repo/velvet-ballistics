#[test]
fn cancel_retires_bound_registry_without_erasing_gate_history()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94110);
    let (mut shard, journal) = make_shard(run)?;
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    shard.handle_cancel(run, Some("operator cancelled".to_string()))?;
    proptest::prop_assert!(!shard.bound_open_gates.contains_key(&GateId::new(7)));
    proptest::prop_assert_eq!(journal.opened()?.len(), 1);
    proptest::prop_assert_eq!(journal.decisions()?.len(), 0);
    Ok(())
}

#[test]
fn kill_retires_bound_registry_without_erasing_gate_history()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94111);
    let (mut shard, journal) = make_shard(run)?;
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    shard.handle_kill(run, None)?;
    proptest::prop_assert!(!shard.bound_open_gates.contains_key(&GateId::new(7)));
    proptest::prop_assert_eq!(journal.opened()?.len(), 1);
    proptest::prop_assert_eq!(journal.decisions()?.len(), 0);
    Ok(())
}
