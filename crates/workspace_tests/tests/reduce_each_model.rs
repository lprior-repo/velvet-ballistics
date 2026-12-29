#![forbid(unsafe_code)]

use vb_core::{
    CapabilitySet, CompiledNodeKind as Kind, CompiledWorkflow, RunFrame, RunId, SlotIdx, SlotValue,
    StepBudget, Taint, ValueStore, new_run_frame,
};
use vb_runtime::engine::{EvidenceCollector, RetryPolicy, RuntimeSignal, drive_deterministic_full};
use vb_runtime::primitives::collect::CollectStates;
use velvet_ballistics_workspace_tests::try_assert_eq;

type ResultOf<T = ()> = Result<T, Box<dyn std::error::Error>>;
const SOURCE: &str = r#"version: velvet-ballistics/v1
name: reduce_each_model
when:
  manual: {}
inputs:
  items:
    is: list
    of: number
    max: 3
steps:
  - id: folded
    reduce:
      variable: total
      input: $input.items
      each: price
      initial: '10'
      steps:
        - id: capture
          set:
            output: captured
            value: "$price + 0"
        - id: add
          set:
            output: updated
            value: "$total + $captured"
  - id: done
    finish:
      result: "$steps.folded"
"#;

struct Run {
    frame: RunFrame,
    store: ValueStore,
    acc: SlotIdx,
    item: SlotIdx,
}

impl Run {
    fn start(plan: &CompiledWorkflow, n: usize, container: Taint) -> ResultOf<Self> {
        let mut frame = new_run_frame(RunId::new(1), plan)?;
        let mut store = ValueStore::new();
        let values = [4, 9, -3].into_iter().take(n).map(SlotValue::I64).collect();
        let marks = [Taint::Clean, Taint::Secret, Taint::Clean]
            .into_iter()
            .take(n)
            .collect();
        let list = store.insert_list_with_taint(values, marks)?;
        let source = plan.input_slots().first().ok_or("missing items")?.slot;
        frame.write_slot_with_taint(source, SlotValue::List(list), container)?;
        let mut run = Self {
            frame,
            store,
            acc: source,
            item: source,
        };
        run.step(plan)?; // copy input to the private reduce slot
        let Kind::ReduceStart {
            input, accumulator, ..
        } = plan.node(run.frame.pc()).ok_or("start")?.kind
        else {
            return Err("missing start".into());
        };
        run.acc = accumulator;
        run.item = input;
        run.step(plan)?;
        Ok(run)
    }

    fn drive(&mut self, plan: &CompiledWorkflow) -> ResultOf<RuntimeSignal> {
        Ok(drive_deterministic_full(
            plan,
            &mut self.frame,
            &mut StepBudget::new(1),
            &mut self.store,
            &[],
            RetryPolicy::NEVER,
            &mut EvidenceCollector::new(),
            &mut CollectStates::new(),
            &CapabilitySet::empty(),
            1,
        )?)
    }

    fn step(&mut self, plan: &CompiledWorkflow) -> ResultOf {
        try_assert_eq!(self.drive(plan)?, RuntimeSignal::StepBudgetExhausted)?;
        Ok(())
    }

    fn restart(&mut self) -> ResultOf {
        let bytes =
            postcard::to_allocvec(&(self.frame.checkpoint_v1(), self.store.checkpoint_v1()))?;
        let (frame, store) = postcard::from_bytes(&bytes)?;
        self.frame = RunFrame::from_checkpoint_v1(frame).map_err(|e| format!("restore: {e:?}"))?;
        self.store = ValueStore::from_checkpoint_v1(store)?;
        Ok(())
    }

    fn cell(&self, slot: SlotIdx) -> ResultOf<String> {
        let SlotValue::I64(value) = self.frame.read_slot(slot)? else {
            return Err("expected number".into());
        };
        Ok(format!(
            "{value}, {}",
            taint_tag(self.frame.read_taint(slot)?)?
        ))
    }
}

// The TLC trace uses the value discriminants, not the taint lattice ranks.
fn taint_tag(taint: Taint) -> ResultOf<u8> {
    match taint {
        Taint::Clean => Ok(0),
        Taint::DerivedFromSecret => Ok(1),
        Taint::Secret => Ok(2),
        Taint::Random => Ok(3),
        Taint::TimeDependent => Ok(4),
        _ => Err(format!("unmodeled taint: {taint:?}").into()),
    }
}

fn iteration(
    run: &mut Run,
    plan: &CompiledWorkflow,
    prefix: &str,
    rows: &mut Vec<String>,
) -> ResultOf {
    rows.push(format!(
        "<<{prefix}, 1, {}, {}>>",
        run.cell(run.acc)?,
        run.cell(run.item)?
    ));
    let captured = plan
        .node(run.frame.pc())
        .and_then(|node| node.output.slot())
        .ok_or("capture")?;
    run.step(plan)?;
    run.restart()?;
    rows.push(format!(
        "<<{prefix}, 2, {}, {}, {}>>",
        run.cell(run.acc)?,
        run.cell(run.item)?,
        run.cell(captured)?
    ));
    run.step(plan)?;
    let copy = plan.node(run.frame.pc()).ok_or("copy")?;
    try_assert_eq!(copy.output.slot(), Some(run.acc))?;
    run.step(plan)?;
    let next = plan.node(run.frame.pc()).ok_or("next")?;
    let Kind::ReduceNext { accumulator, .. } = next.kind else {
        return Err("missing next".into());
    };
    try_assert_eq!((accumulator, next.output.slot()), (run.acc, Some(run.item)))?;
    rows.push(format!("<<{prefix}, 3, {}>>", run.cell(run.acc)?));
    run.step(plan)?;
    Ok(())
}

fn trace(plan: &CompiledWorkflow, n: usize, container: Taint, rows: &mut Vec<String>) -> ResultOf {
    let mut run = Run::start(plan, n, container)?;
    let key = format!("{n}, {}", taint_tag(container)?);
    for i in 1..=n {
        iteration(&mut run, plan, &format!("{key}, {i}"), rows)?;
    }
    let finish = plan.node(run.frame.pc()).ok_or("finish")?;
    let Kind::ReduceFinish { accumulator } = finish.kind else {
        return Err("missing finish".into());
    };
    try_assert_eq!(
        (accumulator, finish.output.slot()),
        (run.acc, Some(run.acc))
    )?;
    run.step(plan)?;
    let expected = *run.frame.read_slot(run.acc)?;
    try_assert_eq!(run.drive(plan)?, RuntimeSignal::Finished(expected))?;
    rows.push(format!("<<{key}, {n}, 4, {}>>", run.cell(run.acc)?));
    Ok(())
}

fn observations(source: &str) -> ResultOf<String> {
    let plan = vb_compile::compile_workflow(source.as_bytes())?;
    let mut rows = Vec::new();
    for n in [0, 1, 3] {
        for mark in [Taint::Clean, Taint::Secret] {
            trace(&plan, n, mark, &mut rows)?;
        }
    }
    rows.sort();
    Ok(rows.join("\n"))
}

const TLC: &str = include_str!("../../../specs/tla/ReduceEach.trace");

#[test]
fn compiler_and_restarted_runtime_match_tlc() -> ResultOf {
    try_assert_eq!(observations(SOURCE)?, TLC.trim_end())?;
    Ok(())
}

#[test]
fn wrong_body_arithmetic_diverges_after_restart() -> ResultOf {
    let mutant = SOURCE.replace("$total + $captured", "$total - $captured");
    let rows = observations(&mutant)?;
    let mismatch = TLC.lines().zip(rows.lines()).find(|(a, b)| a != b);
    try_assert_eq!(
        mismatch,
        Some(("<<1, 0, 1, 3, 14, 0>>", "<<1, 0, 1, 3, 6, 0>>"))
    )?;
    Ok(())
}
