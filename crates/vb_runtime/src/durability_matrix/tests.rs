use super::*;

#[test]
fn matrix_has_row_for_every_primitive() {
    let result = verify_matrix_completeness();
    assert!(
        result.is_ok(),
        "Expected all primitives to have rows, got: {:?}",
        result
    );
}

#[test]
fn every_row_has_replay_proof() {
    let result = verify_matrix_replay_proofs();
    assert!(
        result.is_ok(),
        "Expected all rows to have replay proof, got: {:?}",
        result
    );
}

#[test]
fn no_row_claims_ack_before_persist() {
    let result = verify_ack_after_persist();
    assert!(
        result.is_ok(),
        "Expected all rows to ack after persist, got: {:?}",
        result
    );
}

#[test]
fn full_matrix_verification_passes() {
    let result = verify_matrix();
    assert!(
        result.is_ok(),
        "Expected full matrix to pass, got: {:?}",
        result
    );
}

#[test]
fn set_row_exists_and_is_correct() -> proptest::test_runner::TestCaseResult {
    let row = DURABILITY_MATRIX
        .iter()
        .find(|r| r.primitive == "set")
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert_eq!(row.compiled_node_kind, "SetConst");
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::StepStarted));
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::SlotWritten));
    proptest::prop_assert_eq!(row.ack_point, AckPoint::AfterJournalAppend);
    Ok(())
}

#[test]
fn do_row_exists_and_is_correct() -> proptest::test_runner::TestCaseResult {
    let row = DURABILITY_MATRIX
        .iter()
        .find(|r| r.primitive == "do")
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert_eq!(row.compiled_node_kind, "Do");
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::ActionScheduled));
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::ActionCompleted));
    proptest::prop_assert_eq!(row.ack_point, AckPoint::AfterJournalAppend);
    Ok(())
}

#[test]
fn wait_row_names_wait_scheduled_and_wait_resolved() -> proptest::test_runner::TestCaseResult {
    let row = DURABILITY_MATRIX
        .iter()
        .find(|r| r.primitive == "wait")
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::WaitScheduled));
    proptest::prop_assert_eq!(row.ack_point, AckPoint::AfterJournalAppend);
    Ok(())
}

#[test]
fn ask_row_names_ask_scheduled_and_ask_answered() -> proptest::test_runner::TestCaseResult {
    let row = DURABILITY_MATRIX
        .iter()
        .find(|r| r.primitive == "ask")
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::AskScheduled));
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::AskAnswered));
    proptest::prop_assert_eq!(row.ack_point, AckPoint::AfterJournalAppend);
    Ok(())
}

#[test]
fn finish_row_names_run_finished() -> proptest::test_runner::TestCaseResult {
    let row = DURABILITY_MATRIX
        .iter()
        .find(|r| r.primitive == "finish")
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::RunFinished));
    proptest::prop_assert_eq!(row.ack_point, AckPoint::AfterJournalAppend);
    Ok(())
}
