const CALLS: [&str; 2] = ["schedule_kernel::after", "schedule_kernel::still_counts"];

#[path = "crates/vb_runtime/src/recovery/full/suspension_rows.rs"]
mod suspension_rows {
impl SuspensionRows {
    fn drop_deadlines(&mut self, step: StepIdx, seq: u64) {
        if let Some(deadlines) = self.deadlines.get_mut(&step) {
            deadlines.retain(|names, _| schedule_kernel::still_counts(*names, seq));
        }
    }

    fn push_turn(&mut self, row: &E) {
        let Some((pause, step, row)) = turn_of(row) else {
            return;
        };
        match pause {
            Pause::Wait => turn(&mut self.waits, step, row),
            Pause::Question => turn(&mut self.asks, step, row),
        }
        if let Row::Scheduled { seq, .. } = row {
            self.drop_deadlines(step, seq);
        }
    }

}

impl RowReader for SuspensionRows {
    fn push(&mut self, row: &E) {
        if *self.run.get_or_insert_with(|| row.run_id()) != row.run_id() {
            return;
        }
        match row {
            E::StepStarted { step, .. } => {
                self.started.insert(*step);
            }
            E::SuspensionDeadlineEvent {
                step,
                schedule_seq,
                deadline_unix_ms,
                ..
            } => {
                let deadlines = self.deadlines.entry(*step).or_default();
                deadlines.insert(schedule_seq.get(), *deadline_unix_ms);
            }
            _ => self.push_turn(row),
        }
    }

}

fn turn_of(row: &E) -> Option<(Pause, StepIdx, Row)> {
    match row {
        E::WaitScheduledEvent {
            seq, step, attempt, ..
        } => Some((Pause::Wait, *step, scheduled(*seq, *attempt))),
        E::AskScheduledEvent {
            seq, step, attempt, ..
        } => Some((Pause::Question, *step, scheduled(*seq, *attempt))),
        E::WaitResolvedEvent { step, attempt, .. } => {
            Some((Pause::Wait, *step, Row::Resolved { attempt: *attempt }))
        }
        E::AskAnsweredEvent { step, attempt, .. } | E::AskTimedOutEvent { step, attempt, .. } => {
            Some((Pause::Question, *step, Row::Resolved { attempt: *attempt }))
        }
        _ => None,
    }
}

const fn scheduled(seq: EventSeq, attempt: u16) -> Row {
    Row::Scheduled {
        seq: seq.get(),
        attempt,
    }
}

fn turn(schedules: &mut Schedules, step: StepIdx, row: Row) {
    match schedule_kernel::after(schedules.get(&step).copied(), row) {
        Some(open) => {
            schedules.insert(step, open);
        }
        None => {
            schedules.remove(&step);
        }
    }
}

}

