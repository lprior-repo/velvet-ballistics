use crate::runtime::tlc_paths::{Check, replay};
use vb_core::action::ActionTicket as Ticket;

struct Shared {
    runtime: Runtime,
    journal: Arc<VolatileRuntimeJournal>,
    tickets: Vec<Ticket>,
}

fn three_runs() -> Check<Shared> {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    let mut tickets = Vec::new();
    for run in (1..=3).map(RunId::new) {
        let workflow = action_then_finish_workflow().ok_or("workflow")?;
        submit_action_then_finish(&runtime, run, workflow)?;
        assert_eq!(runtime.tick_all(), Ok(true));
        tickets.push(
            runtime
                .lookup_pending_action_ticket(run, 0)
                .ok_or("ticket")?,
        );
    }
    Ok(Shared {
        runtime,
        journal,
        tickets,
    })
}

fn send(shared: &mut Shared, op: &str) -> Check {
    let (kind, number) = op.split_at(op.len() - 1);
    let run = RunId::new(number.parse()?);
    let ticket = *shared
        .tickets
        .iter()
        .find(|ticket| ticket.run == run)
        .ok_or("no such run")?;
    let value = SlotValue::I64(99);
    match kind {
        "finish" => shared.runtime.complete_action_from_ipc(
            ticket,
            ActionOutputReady {
                output_slot: SlotIdx::new(1),
                value,
                taint: Taint::Clean,
                encoded_len: encoded_len(&value),
            },
        )?,
        "fail" => shared
            .runtime
            .fail_action_from_ipc(ticket, ActionFailureCode::Rejected.into())?,
        "cancel" => shared.runtime.cancel_run_from_ipc(run)?,
        _ => return Err("unknown command".into()),
    }
    Ok(())
}

/// The run's state as its own rows tell it, checked against what the shard holds.
fn state_of(shared: &Shared, ticket: Ticket) -> Check<char> {
    let ends: String = shared
        .journal
        .snapshot()?
        .iter()
        .filter(|row| row.run_id() == ticket.run)
        .filter_map(|row| match row {
            RuntimeJournalEvent::RunFinished { .. } => Some('S'),
            RuntimeJournalEvent::RunFailed { .. } => Some('F'),
            RuntimeJournalEvent::RunCancelled { .. } => Some('C'),
            _ => None,
        })
        .collect();
    let shard = shared.runtime.shard_for(ticket.run)?;
    assert_eq!(shard.run_state_contains(ticket.run), ends.is_empty());
    assert_eq!(shard.terminal_runs_contains(ticket.run), !ends.is_empty());
    assert_eq!(
        shard.pending_action_get(ticket.run),
        ends.is_empty().then_some(ticket)
    );
    let mut ends = ends.chars();
    let state = ends.next().unwrap_or('O');
    if ends.next().is_some() {
        return Err(format!("{:?} ended twice", ticket.run).into());
    }
    Ok(state)
}

fn step(mut shared: Shared, op: &str) -> Check<(Shared, String)> {
    let reply = if op == "tick" {
        assert_eq!(shared.runtime.tick_all(), Ok(true));
        "Ok"
    } else {
        send(&mut shared, op)?;
        "Accepted"
    };
    let states = shared
        .tickets
        .iter()
        .map(|ticket| state_of(&shared, *ticket))
        .collect::<Check<String>>()?;
    Ok((shared, format!("{reply}|{states}")))
}

#[test]
fn run_isolation_replays_every_tlc_path() -> Check {
    let rows = include_str!("../../tests/fixtures/run_isolation.txt");
    assert_eq!(replay(rows, three_runs, step)?, 297);
    Ok(())
}
