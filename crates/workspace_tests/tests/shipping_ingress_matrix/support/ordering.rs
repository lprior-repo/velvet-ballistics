use velvet_ballistics_workspace_tests::ensure;

use super::*;
pub(crate) fn assert_ordering(events: &[JournalEvent], run: RunId) -> TestResult {
    let accepted = events
        .iter()
        .position(|event| matches!(event, JournalEvent::RunAccepted { run: actual, .. } if *actual == run))
        .ok_or("missing RunAccepted")?;
    let first_step_or_slot = events.iter().position(|event| {
        matches!(
            event,
            JournalEvent::StepStarted { run: actual, .. }
                | JournalEvent::SlotWrittenEvent { run: actual, .. }
                if *actual == run
        )
    });
    if let Some(index) = first_step_or_slot {
        ensure!(
            accepted < index,
            "RunAccepted must precede step/slot events"
        )?;
    }

    let action_scheduled = events.iter().position(|event| {
        matches!(
            event,
            JournalEvent::ActionScheduledTicket { ticket, .. } if ticket.run == run
        )
    });
    let action_completed = events.iter().position(|event| {
        matches!(
            event,
            JournalEvent::ActionCompletedEnvelope { ticket, .. } if ticket.run == run
        )
    });
    if let (Some(scheduled), Some(completed)) = (action_scheduled, action_completed) {
        ensure!(
            scheduled < completed,
            "ActionScheduled must precede completion"
        )?;
    }

    let terminal = events.iter().position(|event| match event {
        JournalEvent::RunFinished { run: actual, .. }
        | JournalEvent::RunFailedEvent { run: actual, .. }
        | JournalEvent::RunCancelled { run: actual, .. }
        | JournalEvent::RunKilled { run: actual, .. } => *actual == run,
        _ => false,
    });
    if let Some(terminal) = terminal {
        for (index, event) in events.iter().enumerate() {
            if matches!(
                event,
                JournalEvent::WaitScheduledEvent { run: actual, .. }
                    | JournalEvent::AskScheduledEvent { run: actual, .. }
                    if *actual == run
            ) {
                ensure!(
                    index < terminal,
                    "WaitScheduled/AskScheduled must precede the terminal event"
                )?;
            }
        }
    }

    if let Some(finished) = events.iter().position(
        |event| matches!(event, JournalEvent::RunFinished { run: actual, .. } if *actual == run),
    ) {
        if let Some(JournalEvent::RunFinished { result, .. }) = events.get(finished) {
            let write = events.iter().position(|event| {
                matches!(
                    event,
                    JournalEvent::SlotWrittenEvent { run: actual, slot, .. }
                        if *actual == run && slot == result
                ) || matches!(
                    event,
                    JournalEvent::ActionCompletedEnvelope { run: actual, output, .. }
                        if *actual == run && output == result
                )
            });
            ensure!(
                write.is_some_and(|index| index < finished),
                "RunFinished result slot must be written before the terminal event"
            )?;
        }
        ensure!(
            !events.iter().skip(finished).skip(1).any(|event| matches!(
                event,
                JournalEvent::RunFinished { .. }
                    | JournalEvent::RunFailedEvent { .. }
                    | JournalEvent::RunCancelled { .. }
                    | JournalEvent::RunKilled { .. }
            )),
            "RunFinished must be the final terminal event"
        )?;
    }
    Ok(())
}
