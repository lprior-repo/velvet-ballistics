use super::*;

#[test]
fn waiting_is_independent_of_eviction_and_released_on_retry() -> crate::test_assertions::TestResult
{
    let mut store = SetAsideStore::new();
    for id in 0..WAITING_RUN_LIMIT {
        let run = RunId::new(u64::try_from(id)?);
        check_condition!(store.register_waiting(run, format!("capacity-{id}")));
    }
    check_condition!(!store.register_waiting(RunId::new(u64::MAX), "extra".into()));
    for id in 0..=SET_ASIDE_LIMIT {
        let run = RunId::new(u64::try_from(
            WAITING_RUN_LIMIT.checked_add(id).ok_or("id")?,
        )?);
        store.record(run, "refused".into());
    }
    check_assert_eq!(store.waiting_count(), u64::try_from(WAITING_RUN_LIMIT)?);
    let (first, more) = store.page(RunId::new(0), 1);
    check_condition!(more);
    check_assert_eq!(first.first().map(|r| r.reason.as_str()), Some("capacity-0"));
    store.remove(RunId::new(0));
    check_assert_eq!(
        store.waiting_count().checked_add(1),
        Some(u64::try_from(WAITING_RUN_LIMIT)?)
    );
    check_condition!(store.register_waiting(RunId::new(u64::MAX), "extra".into()));
    let (last, more) = store.page(RunId::new(u64::MAX), 1);
    check_condition!(!more);
    check_assert_eq!(last.first().map(|r| r.reason.as_str()), Some("extra"));
    Ok(())
}
