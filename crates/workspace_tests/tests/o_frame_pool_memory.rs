#![forbid(unsafe_code)]
//! Frames of finished runs are kept only up to a stated number of bytes. One test: it reads this process's memory.
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts, node};
use vb_core::{
    CapabilitySet, CompiledWorkflow, ConstIdx, ConstValue, RunId, RuntimePolicy, SlotIdx, StepIdx,
    WorkflowDigest,
};
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn workflow(slots: u16) -> TestResult<CompiledWorkflow> {
    let set = CompiledNodeKind::SetConst {
        value: ConstIdx::new(0),
    };
    let finish = CompiledNodeKind::Finish {
        result: SlotIdx::ZERO,
    };
    let mut digest = [7_u8; 32];
    digest[..2].copy_from_slice(&slots.to_le_bytes());
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "shape".into(),
        digest: WorkflowDigest::from_bytes(digest),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::new([
            node(
                StepIdx::ZERO,
                set,
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            node(StepIdx::new(1), finish, None, None),
        ]),
        expressions: Box::default(),
        accessors: Box::default(),
        constants: Box::new([ConstValue::I64(1)]),
        slot_count: slots,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new(["value".into(), "done".into()]),
        input_slots: Box::default(),
    })?)
}

fn resident_kib() -> TestResult<u64> {
    let status = std::fs::read_to_string("/proc/self/status")?;
    let line = status
        .lines()
        .find(|line| line.starts_with("VmRSS"))
        .ok_or("VmRSS")?;
    Ok(line
        .split_whitespace()
        .nth(1)
        .ok_or("VmRSS value")?
        .parse()?)
}

#[test]
fn finished_runs_of_many_shapes_do_not_grow_the_server() -> TestResult {
    let mut shard = Shard::new(ShardConfig {
        policy: RuntimePolicy::Relaxed,
        ..ShardConfig::default()
    })?;
    let before = resident_kib()?;
    for offset in 0..8_u16 {
        let run = RunId::new(u64::from(offset) + 1);
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow: workflow(1_000 + offset)?,
            caps: CapabilitySet::empty(),
        })?;
        shard.tick()?;
    }
    try_assert_eq!(shard.counters().snapshot().runs_completed, 8)?;
    let grown = resident_kib()?.saturating_sub(before);
    ensure!(grown < 32 * 1024, "eight finished runs keep {grown} KiB")?;
    Ok(())
}
