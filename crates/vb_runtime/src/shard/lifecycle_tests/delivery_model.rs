use super::{
    ActionId, RunId, RuntimeError, RuntimeJournalEvent, Shard, ShardCommand, SlotIdx, SlotValue,
    StepIdx, StopJournal, require_workflow, small_config, submit_run, suspended_workflow,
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

/// Places the run and, for a run whose submission is still queued, leaves that
/// submission at the head of the queue.
fn place(shard: &mut Shard, run: &str) -> Check {
    match run {
        "Unknown" => (),
        "Starting" => shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: RUN,
            workflow: require_workflow("delivery", suspended_workflow())?,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0,
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        })?,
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

/// The rows a real command cannot produce on demand: the shard settles them the
/// same way, whatever the command was.
fn deliver_torn(shard: &mut Shard) -> crate::RuntimeResult<()> {
    shard.settle_delivery(RUN, |shard| {
        shard.append_journal_event(RuntimeJournalEvent::StepStarted {
            run: RUN,
            step: StepIdx::ZERO,
            attempt: 1,
        })?;
        Err(RuntimeError::RunNotFound)
    })
}

fn deliver_denial_over_budget([run, settled, after, wrote]: [&str; 4]) -> Check {
    let (over, rows) = super::gate_bound_submission::settled_denial_over_budget(RUN)
        .map_err(|error| error.to_string())?;
    check_assert_eq!((run, settled), ("Live", "RunEnded"));
    check_assert_eq!(if over { "Retained" } else { "Live" }, after);
    check_assert_eq!(rows, wrote.parse::<usize>()?);
    Ok(())
}

fn deliver([run, mode, settled, after, wrote]: [&str; 5]) -> Check {
    if mode == "Budget" {
        return deliver_denial_over_budget([run, settled, after, wrote]);
    }
    let journal = stop_journal();
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    place(&mut shard, run)?;
    let before = journal.accepted.snapshot()?.len();
    journal.refuse.store(mode == "Fault", Ordering::Relaxed);
    let result = if mode == "Torn" {
        deliver_torn(&mut shard).map(|()| true)
    } else {
        shard.enqueue(ShardCommand::IpcCancel { run: RUN })?;
        shard.tick()
    };
    check_assert_eq!(
        result.is_ok(),
        settled != "Stop",
        "{run} {mode}: {result:?}"
    );
    check_assert_eq!(phase(&shard), after, "{run} {mode}");
    let rows = journal
        .accepted
        .snapshot()?
        .iter()
        .skip(before)
        .filter(|event| !matches!(event, RuntimeJournalEvent::ActionAbandoned { .. }))
        .count();
    check_assert_eq!(rows, wrote.parse::<usize>()?, "{run} {mode}");
    let noticed = shard.trace_ring_mut().take_dropped_command();
    check_assert_eq!(
        noticed.is_some(),
        settled == "Refused" || run == "Retained",
        "{run} {mode}: a dropped command is reported"
    );
    if settled == "Refused" {
        check_assert_eq!(shard.tick(), Ok(true), "the shard must keep serving");
        check_assert_eq!(journal.accepted.snapshot()?.len(), before);
    }
    Ok(())
}

fn request([run, queued, answer, after]: [&str; 4]) -> Check {
    let mut runtime = Runtime::new(std::num::NonZeroUsize::MIN, small_config(), stop_journal())?;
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
    check_assert_eq!(observed, answer, "{run} {queued}");
    let shard = runtime.shard_for_test(RUN)?;
    let submissions = u32::from(run == "Starting");
    check_assert_eq!(
        shard.command_queue.pending_for(RUN) - submissions,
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
    check_assert_eq!((deliveries, requests), (6, 8));
    Ok(())
}

proptest::proptest! {
    #[test]
    fn only_an_effect_free_or_final_refusal_is_dropped(
        failed: bool, refusal: bool, before: u64, step in 0_u64..3, ended: bool,
    ) {
        let after = before.wrapping_add(step);
        let expected = match (failed, refusal, step, ended) {
            (false, ..) => Settlement::Applied,
            (true, true, 0, _) => Settlement::Refused,
            (true, true, _, true) => Settlement::RunEnded,
            _ => Settlement::Stop,
        };
        proptest::prop_assert_eq!(settle(failed, refusal, before, after, ended), expected);
    }
}
