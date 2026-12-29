#![forbid(unsafe_code)]

use std::{
    num::NonZeroUsize,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use vb_core::{
    CompiledNodeKind as K, CompiledWorkflow, RunId, RuntimePolicy::Strict, SlotValue, StepIdx,
    Taint, ValueStore, WorkflowDigest, WorkflowId, root_bundle::OwnedRootBundle,
};
use vb_runtime::{
    journal::StorageRuntimeJournal, primitives::collect::CollectPaginationState, runtime::Runtime,
    shard::ShardConfig,
};
use vb_storage::{
    DecodedSlotWrittenExtra, FjallJournal, JournalEvent as Event, OwnedRunInputsRecordV1,
    RunHeaderRecord, RunSubmission, WorkflowSourceRecord,
    recovery::{
        RecoveryError,
        complete_scalar::{OwnedCollectReplaySnapshot as Snapshot, ReplayImage, RunReplay},
    },
};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(901);
const SOURCE: &str = r#"version: velvet-ballistics/v1
name: collect_cut
when: {manual: {}}
inputs: {entries: {is: list, of: number, max: 10}}
steps:
  - id: gathered
    collect:
      source: '$input.entries'
      variable: batch
      pages: 10
      items: 1
      steps:
        - id: copy
          set: {output: copied, value: '$batch'}
  - id: done
    finish: {result: '$step.gathered'}
"#;

fn inputs(plan: &CompiledWorkflow) -> Test<OwnedRootBundle> {
    let mut store = ValueStore::with_max_slots(plan.resource_contract().max_slots);
    if let Some(meta) = plan.source_metadata() {
        vb_core::workflow::source_metadata::seed_source_symbols(meta, &mut store)?;
    }
    let list = store.insert_list_with_taint(
        Box::new([7, 9, 11].map(SlotValue::I64)),
        Box::new([Taint::Secret; 3]),
    )?;
    let input = plan.input_slots().first().ok_or("missing input")?.slot;
    Ok(OwnedRootBundle::new(
        Box::new([(input, SlotValue::List(list), Taint::Secret)]),
        store.checkpoint_v1(),
        plan,
    )?)
}

fn journal_rows(plan: &CompiledWorkflow, roots: &OwnedRootBundle) -> Test<Vec<Event>> {
    let dir = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(dir.path(), None)?);
    let artifact = vb_storage::admission::prepare_compiled_artifact(plan, Strict, &[])?;
    let digest = WorkflowDigest::from_bytes(blake3::hash(SOURCE.as_bytes()).into());
    let source = WorkflowSourceRecord {
        digest,
        source: SOURCE.as_bytes().to_vec(),
    };
    let record = OwnedRunInputsRecordV1::new(RUN, artifact.digest, digest, roots, plan)?;
    let header = RunHeaderRecord {
        run: RUN,
        workflow_id: WorkflowId::new(0),
        compiled_digest: plan.digest(),
        status: 0,
        accepted_at_ms: u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?,
    };
    let submission = RunSubmission::owned(source, artifact, record, header)?;
    journal.commit_run_submission(&submission, Strict)?;
    let config = ShardConfig {
        policy: Strict,
        step_budget_per_tick: 1,
        ..Default::default()
    };
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        config,
        StorageRuntimeJournal::shared_strict(journal.clone()),
    )?;
    runtime.activate_owned_submission(RUN, digest)?;
    for _ in 0..64 {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    try_assert_eq!(runtime.counters_snapshot().runs_completed, 1)?;
    drop(runtime);
    drop(journal);
    Ok(FjallJournal::open(dir.path(), None)?.events_for_run_full(RUN)?)
}

// Project just the writes from CollectDrive.Paged. The compiler emits a different
// body than the model's Nop, so compare collect operations, not absolute PCs.
fn model() -> Test<Vec<(&'static str, Option<usize>)>> {
    let mut cuts = Vec::new();
    for row in include_str!("../../vb_runtime/tests/fixtures/collect_drive.txt").lines() {
        let fields = row.split('|').collect::<Vec<_>>();
        let [
            kind,
            "Paged",
            _,
            _,
            _,
            executed,
            _,
            _,
            _,
            _,
            _,
            _,
            _,
            state,
            _,
            _,
            items,
            pages,
        ] = fields.as_slice()
        else {
            continue;
        };
        if matches!(*kind, "CollectStart" | "CollectNext" | "CollectFinish") {
            try_assert_eq!(items, pages)?;
            let cursor = if *state == "-" {
                None
            } else {
                Some(items.parse::<usize>()?)
            };
            cuts.push((executed.parse::<usize>()?, (*kind, cursor)));
        }
    }
    cuts.sort_by_key(|(executed, _)| *executed);
    try_assert_eq!(cuts.len(), 5)?;
    Ok(cuts.into_iter().map(|(_, cut)| cut).collect())
}

fn check_write(
    plan: &CompiledWorkflow,
    step: StepIdx,
    row: &Event,
    snap: Snapshot,
) -> Test<(&'static str, Option<usize>)> {
    let Event::SlotWrittenEvent {
        run,
        seq,
        slot,
        extra: Some(bytes),
        value: Some(value),
        ..
    } = row
    else {
        return Err("snapshot outside slot capture".into());
    };
    try_assert_eq!(
        (snap.run, snap.seq, snap.step, snap.slot),
        (*run, *seq, step, *slot)
    )?;
    let node = plan.node(step).ok_or("step missing")?;
    let (kind, expected) = match node.kind {
        K::CollectStart { .. } => ("CollectStart", node.output.slot()),
        K::CollectNext { collector_slot, .. } => ("CollectNext", Some(collector_slot)),
        K::CollectFinish { .. } => ("CollectFinish", node.output.slot()),
        _ => return Err("non-collect snapshot".into()),
    };
    try_assert_eq!(expected, Some(*slot))?;
    let DecodedSlotWrittenExtra::Envelope(envelope) =
        vb_storage::decode_slot_written_extra(bytes).map_err(|e| format!("{e:?}"))?
    else {
        return Err("legacy evidence".into());
    };
    try_assert_eq!(envelope.taint, Taint::Secret)?;
    if let Some(state) = snap.state {
        let extra = envelope.frame_extra.ok_or("missing pagination")?;
        let page: CollectPaginationState = postcard::from_bytes(&extra)?;
        try_assert_eq!((page.run_id, page.collector_slot), (RUN, *slot))?;
        try_assert_eq!((page.page_size, page.item_count, page.limit), (1, 3, 10))?;
        try_assert_eq!(
            (state.source, state.current_page, state.cursor),
            (page.source, page.current_page, page.cursor)
        )?;
        try_assert_eq!(
            (state.page_size, state.item_count, state.limit, state.taint),
            (1, 3, 10, Taint::Secret)
        )?;
        try_assert_eq!(
            postcard::from_bytes::<SlotValue>(value)?,
            SlotValue::List(state.current_page)
        )?;
    } else {
        try_assert_eq!(envelope.frame_extra.is_some(), kind == "CollectFinish")?;
    }
    Ok((kind, snap.state.map(|s| s.cursor)))
}

fn check_cut(
    plan: &CompiledWorkflow,
    image: ReplayImage,
    rows: &[Event],
    writes: &[Snapshot],
) -> Test {
    let mut resumed = RunReplay::from_image(plan, image.clone())?;
    ensure!(resumed.take_collect_snapshots().is_empty())?;
    let cut = image.last_seq();
    let stale = rows
        .iter()
        .find(|row| row.seq().get() == cut)
        .ok_or("cut row missing")?;
    let suffix = rows.iter().filter(|row| row.seq().get() > cut);
    let skipped = suffix.clone().nth(1).ok_or("no skipped successor")?;
    for bad in [stale, skipped] {
        let mut probe = resumed.clone();
        ensure!(
            matches!(probe.push(bad), Err(RecoveryError::ReplayDivergence { detail, .. })
                if detail == "incomplete bound event sequence")
        )?;
        try_assert_eq!(probe.image().as_ref(), Some(&image))?;
        ensure!(probe.take_collect_snapshots().is_empty())?;
    }
    for row in suffix {
        resumed.push(row)?;
    }
    let pending = writes
        .iter()
        .copied()
        .filter(|s| s.seq.get() > cut)
        .collect::<Vec<_>>();
    try_assert_eq!(resumed.take_collect_snapshots(), pending)?;
    ensure!(resumed.take_collect_snapshots().is_empty())?;
    resumed.finish()?;
    Ok(())
}

// A wrong suffix can arrive after evidence has accumulated but before the
// consumer drains it. Neither rewind nor skip may discard or reorder that batch.
fn check_pending_cut(
    plan: &CompiledWorkflow,
    cuts: &[ReplayImage],
    rows: &[Event],
    writes: &[Snapshot],
) -> Test {
    let [start, earlier, here, later, _] = cuts else {
        return Err("expected five collect cuts".into());
    };
    let [_, first, second, third, last] = writes else {
        return Err("expected five retained writes".into());
    };
    let mut replay = RunReplay::from_image(plan, start.clone())?;
    for row in rows
        .iter()
        .filter(|row| row.seq().get() > start.last_seq() && row.seq().get() <= here.last_seq())
    {
        replay.push(row)?;
    }
    try_assert_eq!(replay.image().as_ref(), Some(here))?;
    ensure!(first.seq.get() < second.seq.get())?;
    for wrong in [earlier, later] {
        let foreign = rows
            .iter()
            .find(|row| row.seq().get() > wrong.last_seq())
            .ok_or("missing adjacent suffix")?;
        let mut probe = replay.clone();
        ensure!(
            matches!(probe.push(foreign), Err(RecoveryError::ReplayDivergence { detail, .. })
            if detail == "incomplete bound event sequence")
        )?;
        try_assert_eq!(probe.image().as_ref(), Some(here))?;
        try_assert_eq!(probe.take_collect_snapshots(), [*first, *second])?;
        ensure!(probe.take_collect_snapshots().is_empty())?;
        for row in rows.iter().filter(|row| row.seq().get() > here.last_seq()) {
            probe.push(row)?;
        }
        try_assert_eq!(probe.take_collect_snapshots(), [*third, *last])?;
        ensure!(probe.take_collect_snapshots().is_empty())?;
        probe.finish()?;
    }
    Ok(())
}

#[test]
fn collect_checkpoint_replays_only_the_unconsumed_slot_evidence() -> Test {
    let plan = vb_compile::compile_workflow(SOURCE.as_bytes())?;
    let roots = inputs(&plan)?;
    let rows = journal_rows(&plan, &roots)?;
    let mut replay = RunReplay::new(&plan, roots.roots(), Some(roots.checkpoint()), RUN)?;
    let mut writes = Vec::new();
    let mut observed = Vec::new();
    let mut cuts = Vec::new();
    let mut active = None;
    let mut captured = false;
    for row in &rows {
        let mut probe = replay.clone();
        replay.push(row)?;
        match row {
            Event::StepStarted { step, .. } => active = Some(*step),
            Event::StepSucceeded { step, .. } => {
                if captured {
                    try_assert_eq!(active, Some(*step))?;
                    captured = false;
                    let image = replay.image().ok_or("missing post-collect cut")?;
                    try_assert_eq!(image.last_seq(), row.seq().get())?;
                    cuts.push(image);
                }
                active = None;
            }
            _ => {}
        }
        let batch = replay.take_collect_snapshots();
        ensure!(replay.take_collect_snapshots().is_empty())?;
        if batch.is_empty() {
            continue;
        }
        let [snap] = batch.as_slice() else {
            return Err("multiple snapshots per capture".into());
        };
        let step = active.ok_or("missing active step")?;
        ensure!(!captured)?;
        captured = true;
        observed.push(check_write(&plan, step, row, *snap)?);
        writes.push(*snap);
        let mut corrupt = row.clone();
        let Event::SlotWrittenEvent { value, .. } = &mut corrupt else {
            return Err("snapshot outside write".into());
        };
        *value = Some(postcard::to_allocvec(&SlotValue::Bool(false))?);
        ensure!(
            matches!(probe.push(&corrupt), Err(RecoveryError::ReplayDivergence { step: at, detail })
                if at == step && detail == "capture differs from artifact replay")
        )?;
    }
    try_assert_eq!(observed, model()?)?;
    try_assert_eq!(cuts.len(), writes.len())?;
    check_pending_cut(&plan, &cuts, &rows, &writes)?;
    for image in cuts {
        check_cut(&plan, image, &rows, &writes)?;
    }
    Ok(())
}
