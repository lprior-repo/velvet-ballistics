use super::*;

#[test]
fn matrix_has_row_for_every_primitive() {
    for &primitive in REQUIRED_PRIMITIVES {
        assert!(
            DURABILITY_MATRIX
                .iter()
                .any(|row| row.primitive == primitive),
            "missing primitive {primitive}"
        );
    }
}

#[test]
fn every_row_has_replay_proof() {
    for row in DURABILITY_MATRIX {
        assert!(
            !row.test_evidence.is_empty(),
            "missing evidence for {row:?}"
        );
    }
}

#[test]
fn no_row_claims_ack_before_persist() {
    for row in DURABILITY_MATRIX {
        assert_ne!(row.ack_point, AckPoint::BeforeJournalAppend, "{row:?}");
    }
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
    proptest::prop_assert!(
        row.journal_events
            .contains(&RecordKind::ActionScheduledTicket)
    );
    proptest::prop_assert!(
        row.journal_events
            .contains(&RecordKind::ActionCompletedEnvelope)
    );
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
    proptest::prop_assert!(row.journal_events.contains(&RecordKind::WaitResolved));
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
