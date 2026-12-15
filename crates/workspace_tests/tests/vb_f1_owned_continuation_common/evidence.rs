use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use super::support::{FINISH, Fixture, NEXT, ROOT, TestResult, VALUES};
use vb_core::{SlotValue, StepIdx, Taint};
use vb_runtime::engine::EvidenceEvent;
use vb_runtime::primitives::collect::CollectFrameExtra;

pub(super) fn assert_pages_and_order(
    fixture: &Fixture,
    events: &[EvidenceEvent],
    after: bool,
) -> TestResult {
    sequence(fixture, events, after)?;
    let collector = fixture.output(StepIdx::new(0))?;
    let pages: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            EvidenceEvent::SlotWritten {
                slot,
                value: SlotValue::List(id),
                taint,
                extra,
            } if *slot == collector => Some((*id, *taint, *extra)),
            _ => None,
        })
        .collect();
    try_assert_eq!(pages.len(), 4)?;
    for (page, (values, cursor)) in pages.iter().take(3).zip(VALUES.chunks(2).zip([2, 4, 5])) {
        page_evidence(fixture, *page, values, cursor)?;
    }
    try_assert_eq!(pages.last(), Some(&(ROOT, Taint::Secret, None)))?;
    if after {
        finish_output(fixture, events)?;
    }
    Ok(())
}

fn sequence(fixture: &Fixture, events: &[EvidenceEvent], after: bool) -> TestResult {
    let expected: &[u16] = if after {
        &[0, 1, 2, 3, 1, 2, 3, 1, 2, 3, 4]
    } else {
        &[0, 1, 2, 3, 1, 2, 3, 1, 2, 3]
    };
    let triples = events.chunks_exact(3);
    ensure!(
        triples.remainder().is_empty(),
        "evidence events must form complete triples, got remainder: {:?}",
        triples.remainder()
    )?;
    try_assert_eq!(
        triples.len(),
        expected.len(),
        "evidence triple count must match expected steps"
    )?;
    for (triple, raw) in triples.zip(expected) {
        let step = StepIdx::new(*raw);
        let output = if step == NEXT {
            None
        } else {
            Some(fixture.output(step)?)
        };
        try_assert_eq!(triple.first(), Some(&EvidenceEvent::StepStarted { step }))?;
        try_assert_eq!(
            triple.last(),
            Some(&EvidenceEvent::StepSucceeded { step, output })
        )?;
    }
    Ok(())
}

type PageEvidence = (
    vb_core::ListId,
    Taint,
    Option<vb_runtime::primitives::collect::CollectFrameExtra>,
);

fn page_evidence(
    fixture: &Fixture,
    (id, taint, extra): PageEvidence,
    values: &[SlotValue],
    cursor: usize,
) -> TestResult {
    try_assert_eq!(fixture.state.store.list(id)?, values)?;
    try_assert_eq!(taint, Taint::Secret)?;
    let live = match extra.ok_or("page missing live evidence")? {
        CollectFrameExtra::Pagination(state) => state,
        CollectFrameExtra::Finalization { .. } => {
            return Err(format!("page evidence carries finalization marker: {id:?}").into());
        }
    };
    try_assert_eq!(live.source, ROOT)?;
    try_assert_eq!(live.current_page, id)?;
    try_assert_eq!(live.collector_slot, fixture.output(StepIdx::new(0))?)?;
    try_assert_eq!(live.run_id, fixture.expected.run)?;
    try_assert_eq!(live.cursor, cursor)?;
    try_assert_eq!(live.item_count, 5)?;
    try_assert_eq!(live.page_size, 2)?;
    try_assert_eq!(live.limit, 6)?;
    Ok(())
}

fn finish_output(fixture: &Fixture, events: &[EvidenceEvent]) -> TestResult {
    let output = fixture.output(FINISH)?;
    let writes: Vec<_> = events
        .iter()
        .filter(|event| {
            matches!(event,
            EvidenceEvent::SlotWritten { slot, value, taint, extra }
            if *slot == output && *value == SlotValue::List(ROOT)
                && *taint == Taint::Secret
                && matches!(
                    extra,
                    Some(CollectFrameExtra::Finalization { .. })
                ))
        })
        .collect();
    try_assert_eq!(writes.len(), 1)?;
    Ok(())
}

#[cfg(test)]
mod sequence_guard_probes {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::super::support::{TestResult, drive, fixture};
    use super::sequence;

    #[test]
    fn valid_cut_stream_passes_both_guards() -> TestResult {
        let mut f = fixture()?;
        let (_, events) = drive(&mut f.state, 10)?;
        try_assert_eq!(events.len(), 30)?;
        sequence(&f, &events, false)?;
        Ok(())
    }

    #[test]
    fn truncated_remainder_is_rejected() -> TestResult {
        let mut f = fixture()?;
        let (_, mut events) = drive(&mut f.state, 10)?;
        try_assert_eq!(events.len(), 30)?;
        events.truncate(28);
        let err = sequence(&f, &events, false)
            .err()
            .ok_or("accepted incomplete triple")?;
        ensure!(err.to_string().ends_with(&format!(
            "evidence events must form complete triples, got remainder: {:?}",
            events.chunks_exact(3).remainder()
        )))?;
        Ok(())
    }

    #[test]
    fn extra_triple_count_mismatch_is_rejected() -> TestResult {
        let mut f = fixture()?;
        let (_, mut events) = drive(&mut f.state, 10)?;
        try_assert_eq!(events.len(), 30)?;
        events.extend_from_within(27..30);
        let err = sequence(&f, &events, false)
            .err()
            .ok_or("accepted extra triple")?;
        ensure!(
            err.to_string().ends_with(
                "evidence triple count must match expected steps\n  left: 11\n right: 10"
            )
        )?;
        Ok(())
    }
}
