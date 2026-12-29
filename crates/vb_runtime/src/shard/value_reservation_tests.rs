use super::{DEFAULT_SHARD_VALUE_BYTES, RESOURCE, ValueReservations, reserved_bytes};
use crate::RuntimeError;
use crate::shard::{Shard, ShardCommand, ShardConfig};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ConstIdx, ExprIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::limits::MAX_VALUE_STORE_BYTES;
use vb_core::value_store::{list_bytes, text_bytes};
use vb_core::workflow::{
    CompiledNodeKind as K, CompiledWorkflow, ExprOp, ExprProgram, ResourceContract, WorkflowParts,
    node,
};
use vb_core::{ConstValue, CoreError, ValueStore};

#[path = "value_insert_replay.rs"]
mod inserts;

use crate::test_assertions::TestResult;

const ROWS: &str = include_str!("../../tests/fixtures/value_ledger.txt");
const UNIT: u64 = MAX_VALUE_STORE_BYTES / 3;

/// Build a list, evaluate `ops` over it, then wait for an hour.
fn waiting(ops: &[ExprOp]) -> TestResult<CompiledWorkflow> {
    let step = StepIdx::new;
    let slot = SlotIdx::new;
    let items = Box::from([slot(0)]);
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "values".into(),
        digest: WorkflowDigest::from_bytes([u8::try_from(ops.len())?; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([
            node(
                step(0),
                K::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(slot(0)),
                Some(step(1)),
            ),
            node(
                step(1),
                K::BuildList { items },
                Some(slot(1)),
                Some(step(2)),
            ),
            node(
                step(2),
                K::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(slot(2)),
                Some(step(3)),
            ),
            node(
                step(3),
                K::WaitUntil {
                    deadline_slot: slot(0),
                },
                None,
                Some(step(4)),
            ),
            node(step(4), K::Finish { result: slot(0) }, None, None),
        ]),
        expressions: Box::new([ExprProgram::try_from_ops(Box::from(ops))?]),
        accessors: Box::default(),
        constants: Box::new([ConstValue::I64(3_600_000)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new(["a".into(), "b".into(), "c".into(), "d".into(), "e".into()]),
        input_slots: Box::default(),
    })?)
}

fn copying() -> TestResult<CompiledWorkflow> {
    waiting(&[
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::LoadSlot(SlotIdx::ZERO),
        ExprOp::Append,
    ])
}

fn counting() -> TestResult<CompiledWorkflow> {
    waiting(&[ExprOp::LoadSlot(SlotIdx::new(1)), ExprOp::Count])
}

fn shard() -> TestResult<Shard> {
    Ok(Shard::new(ShardConfig {
        policy: vb_core::RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    })?)
}

fn submit(shard: &mut Shard, run: u64, workflow: CompiledWorkflow) -> Result<bool, RuntimeError> {
    let run = RunId::new(run);
    let caps = CapabilitySet::empty();
    shard.enqueue(ShardCommand::Submit {
        run,
        workflow,
        caps,
    })?;
    shard.tick()
}

#[test]
fn value_ledger_replays_tlc_rows() -> TestResult {
    let mut kinds = [0, 0];
    for row in ROWS.lines() {
        let mut fields = row.split('|');
        let [
            Some(kind),
            Some(before),
            Some(asked),
            Some(outcome),
            Some(after),
            None,
        ] = std::array::from_fn(|_| fields.next())
        else {
            return Err(row.into());
        };
        let (before, asked, after): (u64, u64, u64) =
            (before.parse()?, asked.parse()?, after.parse()?);
        match kind {
            "Submit" => {
                kinds[0] += 1;
                check_assert_eq!(asked, 3, "{row}");
                replay_submit(before, outcome, after).map_err(|error| format!("{row}: {error}"))?;
            }
            "Insert" => {
                kinds[1] += 1;
                replay_insert(before, asked, outcome, after)?;
                inserts::replay(before, asked, outcome, after)?;
            }
            _ => return Err(row.into()),
        }
    }
    check_assert_eq!(kinds, [3, 8]);
    Ok(())
}

fn replay_submit(before: u64, outcome: &str, after: u64) -> TestResult {
    let limit = 6 * UNIT;
    let mut shard = shard()?;
    shard.set_value_bytes_limit(limit)?;
    for run in 0..before / 3 {
        submit(&mut shard, run + 1, copying()?)?;
    }
    check_assert_eq!(shard.value_bytes_reserved(), (before * UNIT, limit));
    let result = submit(&mut shard, 9, copying()?);
    let expected = match outcome {
        "Accepted" => Ok(true),
        "Refused" => Err(RuntimeError::ResourceQuotaExceeded {
            resource: RESOURCE,
            requested: (before + 3) * UNIT,
            available: limit,
        }),
        _ => return Err(outcome.into()),
    };
    check_assert_eq!(result, expected);
    check_assert_eq!(shard.value_bytes_reserved(), (after * UNIT, limit));
    check_assert_eq!(
        shard.run_state_contains(RunId::new(9)),
        outcome == "Accepted"
    );
    Ok(())
}

fn blob(units: u64) -> TestResult<Vec<u8>> {
    Ok(vec![0; usize::try_from(units * UNIT - text_bytes(0))?])
}

fn replay_insert(before: u64, asked: u64, outcome: &str, after: u64) -> TestResult {
    let mut ledger = ValueReservations {
        limit: 6 * UNIT,
        ..Default::default()
    };
    reserve_run(&mut ledger, RunId::new(1))?;
    reserve_run(&mut ledger, RunId::new(2))?;
    let mut store = ValueStore::new();
    for _ in 0..before {
        store.insert_blob(blob(1)?)?;
    }
    check_assert_eq!(store.used_bytes(), before * UNIT);
    let result = store.insert_blob(blob(asked)?).map(|_| ());
    let expected = match outcome {
        "Stored" => Ok(()),
        "Refused" => Err(CoreError::BudgetExceeded {
            budget: RESOURCE,
            limit: MAX_VALUE_STORE_BYTES,
        }),
        _ => return Err(outcome.into()),
    };
    check_assert_eq!(result, expected);
    check_assert_eq!(store.used_bytes(), after * UNIT);
    // The exported refusal observes the intact store before Insert invokes End.
    if result.is_err() {
        ledger.release(RunId::new(1))?;
    }
    replay_restart(ledger, outcome == "Stored")
}

fn reserve_run(ledger: &mut ValueReservations, run: RunId) -> TestResult {
    let total = ledger.admit(run, MAX_VALUE_STORE_BYTES)?;
    ledger.reserve_slot()?;
    ledger.charge(run, MAX_VALUE_STORE_BYTES, total);
    Ok(())
}

// Restart stores only live runs. Recover must rebuild their exact ownership.
fn replay_restart(mut ledger: ValueReservations, stored: bool) -> TestResult {
    let subject = RunId::new(1);
    let peer = RunId::new(2);
    let expected = if stored { 6 * UNIT } else { 3 * UNIT };
    check_assert_eq!(ledger.reserved, expected);
    check_assert_eq!(ledger.runs.get(&peer), Some(&MAX_VALUE_STORE_BYTES));
    check_assert_eq!(
        ledger.runs.get(&subject),
        stored.then_some(&MAX_VALUE_STORE_BYTES)
    );
    let live = ledger.runs.clone();
    ledger.release_all();
    check_assert_eq!(ledger.reserved, 0);
    check_condition!(ledger.runs.is_empty());
    check_assert_eq!(ledger.limit, 6 * UNIT);
    for run in live.keys() {
        reserve_run(&mut ledger, *run)?;
    }
    check_assert_eq!(ledger.runs, live);
    check_assert_eq!(ledger.reserved, expected);
    Ok(())
}

#[test]
fn a_run_gives_its_reservation_back_when_it_ends() -> TestResult {
    let mut shard = shard()?;
    submit(&mut shard, 1, copying()?)?;
    submit(&mut shard, 2, counting()?)?;
    let small = list_bytes(1);
    check_assert_eq!(
        shard.value_bytes_reserved(),
        (MAX_VALUE_STORE_BYTES + small, DEFAULT_SHARD_VALUE_BYTES)
    );
    check_assert_eq!(
        submit(&mut shard, 2, counting()?),
        Err(RuntimeError::RunAlreadyExists)
    );
    let too_low = shard.set_value_bytes_limit(MAX_VALUE_STORE_BYTES);
    check_condition!(matches!(
        too_low,
        Err(RuntimeError::ResourceQuotaExceeded { .. })
    ));
    shard.enqueue(ShardCommand::Cancel {
        run: RunId::new(1),
        reason: None,
    })?;
    shard.tick()?;
    check_assert_eq!(shard.value_bytes_reserved().0, small);
    shard.release_all_admission_quotas()?;
    check_assert_eq!(shard.value_bytes_reserved().0, 0);
    Ok(())
}

#[test]
fn a_plan_without_copies_or_loops_reserves_what_it_builds() -> TestResult {
    check_assert_eq!(reserved_bytes(&copying()?), MAX_VALUE_STORE_BYTES);
    check_assert_eq!(reserved_bytes(&counting()?), list_bytes(1));
    let mut parts = counting()?.to_parts();
    parts.input_slots = Box::from([vb_core::CompiledInputSlot {
        slot: SlotIdx::new(3),
        kind: vb_core::InputSlotKind::List,
        constraint: vb_core::CompiledInputConstraint::required(),
    }]);
    parts.slot_count = 4;
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    check_assert_eq!(reserved_bytes(&workflow), MAX_VALUE_STORE_BYTES);
    Ok(())
}
