#![forbid(unsafe_code)]

use super::{EvidenceEvent, RuntimeSignal, SOURCE, SlotValue, SourceRun, Taint};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

#[test]
fn omitted_dimension_is_one_for_each_small_collect_bound() -> Result<(), String> {
    for bound in 1..=5 {
        for len in 0..=6 {
            let values = (0..len).map(SlotValue::I64).collect::<Vec<_>>();
            for (field, width) in [("pages", 1), ("items", bound)] {
                let source =
                    SOURCE.replace("pages: 3\n      items: 2", &format!("{field}: {bound}"));
                let mut run = SourceRun::new(&source, &values, Taint::Clean)?;
                check_collect(&mut run, &values, bound, width)
                    .map_err(|error| format!("{field}: {bound}, len: {len}: {error}"))?;
            }
        }
    }
    Ok(())
}

fn check_collect(
    run: &mut SourceRun,
    values: &[SlotValue],
    limit: usize,
    width: usize,
) -> Result<(), String> {
    let signal = run.drive(64);
    run.assert_input(values, Taint::Clean)?;
    let slot = run.output(1)?;
    let events = run.evidence.drain();
    let mut writes = page_writes(&events, slot);
    if values.len() > limit {
        ensure!(matches!(
            signal,
            Err(vb_runtime::engine::RuntimeEngineError::Core(
                vb_core::EngineError::CollectItemLimitExceeded
            ))
        ))?;
    } else {
        let Ok(RuntimeSignal::Finished(SlotValue::List(result))) = signal else {
            return Err(format!("unexpected result: {signal:?}"));
        };
        try_assert_eq!(run.store.list(result).map_err(|e| e.to_string())?, values)?;
        for page in values.chunks(width) {
            let id = writes.next().ok_or("missing page")?;
            try_assert_eq!(run.store.list(id).map_err(|e| e.to_string())?, page)?;
        }
    }
    ensure!(writes.next().is_none())?;
    Ok(())
}

fn page_writes(
    events: &[EvidenceEvent],
    slot: vb_core::SlotIdx,
) -> impl Iterator<Item = vb_core::ListId> + '_ {
    events.iter().filter_map(move |event| match event {
        EvidenceEvent::SlotWritten {
            slot: output,
            value: SlotValue::List(id),
            ..
        } if *output == slot => Some(*id),
        _ => None,
    })
}
