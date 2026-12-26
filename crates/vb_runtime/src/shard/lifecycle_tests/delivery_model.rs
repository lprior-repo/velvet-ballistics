use super::{
    RunId, RuntimeError, Shard, ShardCommand, SlotIdx, SlotValue, StopJournal, require_workflow,
    small_config, submit_run, suspended_workflow,
};
use crate::journal::VolatileRuntimeJournal;
use crate::runtime::Runtime;
use crate::shard::delivery::{Settlement, settle};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(50_951);

fn stop_journal() -> Arc<StopJournal> {
    Arc::new(StopJournal {
        accepted: VolatileRuntimeJournal::new(),
        attempted: Mutex::new(None),
        refuse: AtomicBool::new(false),
    })
}

fn place(shard: &mut Shard, run: &str) -> Check {
    match run {
        "Unknown" => (),
        "Live" => submit_run(
            shard,
            RUN,
            require_workflow("delivery", suspended_workflow())?,
            &[(SlotIdx::ZERO, SlotValue::I64(0))],
        ),
        "Retained" => {
            shard.checked_out_run_insert(RUN)?;
            shard.terminal_runs_insert(RUN)?;
        }
        other => return Err(other.into()),
    }
    Ok(())
}

fn phase(shard: &Shard) -> &'static str {
    if shard.run_state_contains(RUN) {
        "Live"
    } else if shard.terminal_runs_contains(RUN) {
        "Retained"
    } else {
        "Unknown"
    }
}

fn deliver([run, mode, settled, after, wrote]: [&str; 5]) -> Check {
    if mode == "Torn" {
        // The journal appends a stop as one batch, so no shard command can tear.
        // The decision that would catch one is still checked.
        assert_eq!(settle(true, true, 3, 4), Settlement::Stop);
        assert_eq!((run, settled, wrote), ("Live", "Stop", "1"));
        return Ok(());
    }
    let journal = stop_journal();
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    place(&mut shard, run)?;
    let before = journal.accepted.snapshot()?.len();
    journal.refuse.store(mode == "Fault", Ordering::Relaxed);
    shard.enqueue(ShardCommand::IpcCancel { run: RUN })?;
    let result = shard.tick();
    assert_eq!(result.is_ok(), settled != "Stop", "{run} {mode}: {result:?}");
    assert_eq!(phase(&shard), after, "{run} {mode}");
    let rows = journal
        .accepted
        .snapshot()?
        .iter()
        .skip(before)
        .filter(|event| matches!(event, crate::journal::RuntimeJournalEvent::RunCancelled { .. }))
        .count();
    assert_eq!(rows, wrote.parse::<usize>()?, "{run} {mode}");
    if settled == "Refused" {
        assert_eq!(shard.tick(), Ok(true), "the shard must keep serving");
        assert_eq!(journal.accepted.snapshot()?.len(), before);
    }
    Ok(())
}

fn request([run, queued, answer, after]: [&str; 4]) -> Check {
    let mut runtime = Runtime::new(std::num::NonZeroUsize::MIN,
        small_config(),
        stop_journal(),
    )?;
    let shard = runtime.shard_for_test(RUN)?;
    place(shard, run)?;
    for _ in 0..queued.parse::<usize>()? {
        shard.enqueue(ShardCommand::IpcCancel { run: RUN })?;
    }
    let observed = match runtime.cancel_run_from_ipc(RUN) {
        Ok(()) => "Accepted",
        Err(RuntimeError::RunNotFound) => "RunNotFound",
        Err(error) => return Err(error.into()),
    };
    assert_eq!(observed, answer, "{run} {queued}");
    let shard = runtime.shard_for_test(RUN)?;
    assert_eq!(
        shard.command_queue.pending_for(RUN),
        after.parse::<u32>()?,
        "{run} {queued}"
    );
    Ok(())
}

#[test]
fn delivery_model_replays_tlc_settlements() -> Check {
    let (mut deliveries, mut requests) = (0, 0);
    for line in include_str!("../../../tests/fixtures/delivery_settlement.txt").lines() {
        let row = line.split('|').collect::<Vec<_>>();
        match *row.as_slice() {
            ["Deliver", run, mode, settled, after, wrote] => {
                deliver([run, mode, settled, after, wrote])?;
                deliveries += 1;
            }
            ["Request", run, queued, answer, after] => {
                request([run, queued, answer, after])?;
                requests += 1;
            }
            _ => return Err(line.into()),
        }
    }
    assert_eq!((deliveries, requests), (5, 6));
    Ok(())
}

proptest::proptest! {
    #[test]
    fn only_an_effect_free_refusal_is_dropped(
        failed: bool, refusal: bool, before: u64, step in 0_u64..3,
    ) {
        let after = before.wrapping_add(step);
        let expected = match (failed, refusal && before == after) {
            (false, _) => Settlement::Applied,
            (true, true) => Settlement::Refused,
            (true, false) => Settlement::Stop,
        };
        proptest::prop_assert_eq!(settle(failed, refusal, before, after), expected);
    }
}
