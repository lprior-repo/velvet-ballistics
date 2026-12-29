#![forbid(unsafe_code)]
//! ValueLedger.Insert through timer-resumed Append.
use vb_core::ConstValue;
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ConstIdx, ExprIdx, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::limits::MAX_VALUE_STORE_BYTES as CAP;
use vb_core::value_store::{list_bytes, text_bytes};
use vb_core::workflow::{
    CompiledNodeKind as K, CompiledWorkflow, ExprOp, ExprProgram, ResourceContract, WorkflowParts,
    node,
};
use vb_runtime::RuntimeError;
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};
use vb_runtime::trace::TraceEvent;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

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
                K::WaitUntil {
                    deadline_slot: slot(0),
                },
                None,
                Some(step(3)),
            ),
            node(
                step(3),
                K::EvalExpr {
                    expr: ExprIdx::new(0),
                },
                Some(slot(2)),
                Some(step(4)),
            ),
            node(
                step(4),
                K::WaitUntil {
                    deadline_slot: slot(0),
                },
                None,
                Some(step(5)),
            ),
            node(step(5), K::Finish { result: slot(0) }, None, None),
        ]),
        expressions: Box::new([ExprProgram::try_from_ops(Box::from(ops))?]),
        accessors: Box::default(),
        constants: Box::new([ConstValue::I64(10)]),
        slot_count: 3,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([
            "a".into(),
            "b".into(),
            "c".into(),
            "d".into(),
            "e".into(),
            "f".into(),
        ]),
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

fn resume(shard: &mut Shard, run: RunId) -> TestResult {
    let entry = shard.timer_entry(run).ok_or("missing timer")?;
    std::thread::sleep(
        entry
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    shard.enqueue(ShardCommand::TimerFired {
        run,
        generation: entry.generation,
        deadline: entry.deadline,
        kind: entry.kind,
    })?;
    assert!(shard.tick()?);
    Ok(())
}

// The pool uses fixed thirds of CAP. For the store, scale the free space
// so the actual two-item Append costs exactly `asked` local units.
fn pad_store(shard: &mut Shard, run: RunId, before: u64, asked: u64) -> TestResult<u64> {
    assert!(matches!(asked, 1 | 2));
    assert_eq!(list_bytes(2) % asked, 0);
    let store = &mut shard.run_state_get_mut(run).ok_or("missing run")?.store;
    let target = CAP - (3 - before) * (list_bytes(2) / asked);
    store.insert_blob(vec![0; usize::try_from(CAP / 3)?])?;
    store.insert_blob(vec![
        0;
        usize::try_from(
            target - store.used_bytes() - text_bytes(0)
        )?
    ])?;
    assert_eq!(store.used_bytes(), target);
    Ok(target)
}

fn replay(pool: u64, before: u64, asked: u64, outcome: &str, after: u64) -> TestResult {
    let mut shard = shard()?;
    shard.set_value_bytes_limit(2 * CAP)?;
    let run = RunId::new(1);
    if pool == 6 {
        submit(&mut shard, 2, copying()?)?;
    }
    submit(&mut shard, 1, copying()?)?;
    assert_eq!(shard.value_bytes_reserved(), (pool * (CAP / 3), 2 * CAP));
    let target = pad_store(&mut shard, run, before, asked)?;
    resume(&mut shard, run)?;
    let failed = shard
        .trace_ring()
        .snapshot_for_run(run, 100)
        .contains(&TraceEvent::RunFailed { run });
    assert_eq!(outcome, if failed { "Refused" } else { "Stored" });
    assert_eq!(shard.value_bytes_reserved(), (after * (CAP / 3), 2 * CAP));
    if failed {
        assert!(submit(&mut shard, 3, copying()?)?);
        assert_eq!(shard.value_bytes_reserved(), (pool * (CAP / 3), 2 * CAP));
    } else {
        assert_eq!(
            shard
                .run_state_get(run)
                .ok_or("lost run")?
                .store
                .used_bytes(),
            target + list_bytes(2)
        );
    }
    assert_eq!(shard.timer_entry(RunId::new(2)).is_some(), pool == 6);
    Ok(())
}
#[test]
fn value_failure_replays_tlc_pool_edges() -> TestResult {
    let rows = include_str!("fixtures/value_failure.txt");
    let mut unique = std::collections::BTreeSet::new();
    for row in rows.lines() {
        assert!(unique.insert(row));
        let fields: Vec<_> = row.split('|').collect();
        let [pool, before, asked, outcome, after] = fields.as_slice() else {
            return Err(row.into());
        };
        replay(
            pool.parse()?,
            before.parse()?,
            asked.parse()?,
            outcome,
            after.parse()?,
        )?;
    }
    assert_eq!(rows.lines().count(), 16);
    Ok(())
}
