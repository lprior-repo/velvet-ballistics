use vb_storage::recovery::RecoveryError;
use vb_storage::recovery::complete_scalar::replay_complete_scalar;

#[derive(Clone, Copy, Debug)]
enum Damage {
    Fence,
    Output,
    Digest,
    MissingCompletion,
}

fn damaged_rows(prefix: &[JournalEvent], damage: Damage) -> TraceResult<Vec<JournalEvent>> {
    let mut rows = prefix.to_vec();
    let Some(JournalEvent::ActionCompletedEnvelope {
        ticket,
        output,
        value_digest,
        ..
    }) = rows.get_mut(9)
    else {
        return Err(TestCaseError::fail(
            "expected the tenth row to complete the action",
        ));
    };
    match damage {
        // The key remains valid. Replay must compare the entire scheduled ticket.
        Damage::Fence => ticket.fencing_token ^= 1,
        Damage::Output => *output = SlotIdx::ZERO,
        Damage::Digest => {
            let [first, ..] = value_digest;
            *first ^= 1;
        }
        Damage::MissingCompletion => {
            rows.remove(9);
        }
    }
    Ok(rows)
}

fn check_receipt_rejections(prefix: &[JournalEvent], plan: &CompiledWorkflow) -> TestCaseResult {
    let mismatch = "action completion evidence mismatch";
    for (damage, expected) in [
        (Damage::Fence, mismatch),
        (Damage::Output, mismatch),
        (Damage::Digest, "action completion value digest mismatch"),
        (Damage::MissingCompletion, "incomplete bound event sequence"),
    ] {
        let rows = damaged_rows(prefix, damage)?;
        let Err(RecoveryError::ReplayDivergence { step, detail }) =
            replay_complete_scalar(&rows, plan)
        else {
            return Err(TestCaseError::fail(format!(
                "expected divergence for {damage:?}"
            )));
        };
        prop_assert_eq!(step, StepIdx::new(1), "{:?}", damage);
        prop_assert_eq!(detail.as_str(), expected, "{:?}", damage);
    }
    Ok(())
}

#[test]
fn commit_boundary_census_handler_receipts_are_verified() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let shape = Shape::HandlerAsk;
        let plan = shape.workflow()?;
        let reference = reference_run(shape)?;
        let prefix = reference
            .rows
            .get(..15)
            .ok_or_else(|| TestCaseError::fail("missing answered ask boundary"))?;
        let frame = replay_complete_scalar(prefix, &plan)?
            .ok_or_else(|| TestCaseError::fail("handler receipts skipped scalar replay"))?
            .into_frame();
        prop_assert_eq!((frame.pc(), frame.executed()), (StepIdx::new(3), 3));
        prop_assert_eq!(*frame.read_slot(SlotIdx::new(1))?, output_value(shape));
        prop_assert_eq!(*frame.read_slot(SlotIdx::new(2))?, answer_value());
        check_receipt_rejections(prefix, &plan)
    })
}
