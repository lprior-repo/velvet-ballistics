use crate::support::{RUN, TestResult, leaf_step, nested_source, prepare, succeeded};
use std::num::NonZeroUsize;
use std::sync::Arc;
use vb_core::{CompiledNodeKind as K, RuntimePolicy, SlotValue, Taint};
use vb_runtime::{journal::StorageRuntimeJournal, runtime::Runtime, shard::ShardConfig};
use vb_storage::FjallJournal;

fn strict(journal: Arc<FjallJournal>) -> TestResult<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            step_budget_per_tick: 1,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(journal),
    )?)
}

#[test]
fn repeated_collect_strict_restart_before_and_after_terminal_next() -> TestResult {
    let source = nested_source("for_each", "collect")?;
    let prepared = prepare(
        &source,
        &[SlotValue::I64(3), SlotValue::I64(5)],
        &[Taint::Secret, Taint::DerivedFromSecret],
    )?;
    let leaf = leaf_step(&prepared.workflow)?;
    let directory = tempfile::tempdir()?;
    let mut journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    journal.commit_run_submission(&prepared.submission, RuntimePolicy::Strict)?;
    let mut runtime = strict(journal.clone())?;
    runtime.activate_owned_submission(RUN, prepared.source_digest)?;
    let mut cuts = Vec::new();
    for _ in 0..128 {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_failed != 0 {
            return Err("collect failed".into());
        }
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
        let live = runtime.inspect_run_state(RUN)?;
        let pc = live.frame.pc();
        let (collector, done) = match prepared.workflow.node(pc).map(|n| &n.kind) {
            Some(K::CollectNext { collector_slot, .. }) => (*collector_slot, false),
            Some(K::CollectFinish { collector_slot }) => (*collector_slot, true),
            _ => continue,
        };
        let cache = live.collect_states.checkpoint_v1();
        let frame = live.frame.checkpoint_v1();
        let store = live.store.checkpoint_v1();
        let pages = cache.total_pages_delivered;
        if cache.entries.len() != usize::from(!done)
            || cache.lineages.len() != usize::from(!done)
            || cache.total_items_consumed != pages
        {
            return Err(format!("invalid live cache {cache:?}").into());
        }
        if live.frame.read_taint(collector)? != Taint::Secret {
            return Err("lost collector taint".into());
        }
        if done && live.frame.read_slot(collector)? != live.frame.read_slot(prepared.input_slot)? {
            return Err("terminal page did not restore source".into());
        }
        cuts.push((pages, done));
        drop(runtime);
        drop(journal);
        journal = Arc::new(FjallJournal::open(directory.path(), None)?);
        runtime = strict(journal.clone())?;
        runtime.recover_and_resume(RUN)?;
        let events = journal.events_for_run_full(RUN)?;
        let restored =
            vb_runtime::primitives::collect::hydrate_collect_states_from_recovered_journal(
                &events,
            )?
            .checkpoint_v1();
        let resumed = vb_storage::recovery::replay_owned_for_each(
            &events,
            &prepared.workflow,
            &prepared.roots,
            Some(&prepared.input_store),
        )?
        .ok_or("expected owned replay")?;
        if restored != cache {
            return Err(format!(
                "pages={pages} finish={done}: live {cache:?}, restored {restored:?}"
            )
            .into());
        }
        if resumed.frame.checkpoint_v1() != frame || resumed.store != store {
            return Err(format!("pages={pages} finish={done}: frame or arena changed").into());
        }
    }
    if cuts
        != [
            (1, false),
            (2, false),
            (2, true),
            (3, false),
            (4, false),
            (4, true),
        ]
    {
        return Err(format!("unexpected restart cuts {cuts:?}").into());
    }
    if runtime.counters_snapshot().runs_completed != 1
        || succeeded(&journal.events_for_run_full(RUN)?, leaf) != 4
    {
        return Err("lost or repeated item work".into());
    }
    Ok(())
}

#[test]
fn terminal_collection_requires_exhaustion_and_exact_source_restore() -> TestResult {
    use vb_core::{ListId, RunId, SlotIdx};
    use vb_runtime::primitives::collect::{CollectPaginationState, CollectStates};
    let source = ListId::new(10);
    let collector = SlotIdx::new(3);
    let mut cache = CollectStates::new();
    let mut state = CollectPaginationState {
        run_id: RUN,
        collector_slot: collector,
        source,
        current_page: ListId::new(12),
        cursor: 1,
        page_size: 1,
        item_count: 2,
        limit: 2,
        time_limit_ms: None,
        start_millis: 0,
    };
    let source_bytes = postcard::to_allocvec(&SlotValue::List(source))?;
    let write = |run, slot, value| -> TestResult<vb_storage::JournalEvent> {
        Ok(vb_storage::JournalEvent::SlotWrittenEvent {
            run,
            seq: vb_storage::EventSeq::new(7),
            slot,
            value: Some(value),
            extra: Some(
                vb_storage::encode_slot_written_extra(Taint::Secret, None)
                    .map_err(|e| format!("{e:?}"))?,
            ),
            attempt: 1,
        })
    };
    cache.upsert(state)?;
    cache.hydrate_journal_events(&[write(RUN, collector, source_bytes.clone())?])?;
    if cache.capture_state(RUN, collector) != Some(state) {
        return Err("removed unfinished collect".into());
    }
    state.cursor = 2;
    state.current_page = ListId::new(13);
    cache.upsert(state)?;
    let before = cache.clone();
    let mut trailing = source_bytes.clone();
    trailing.push(0);
    for row in [
        write(RunId::new(999), collector, source_bytes.clone())?,
        write(RUN, SlotIdx::ZERO, source_bytes.clone())?,
        write(
            RUN,
            collector,
            postcard::to_allocvec(&SlotValue::List(state.current_page))?,
        )?,
        write(RUN, collector, trailing)?,
    ] {
        cache.hydrate_journal_events(&[row])?;
        if cache != before {
            return Err("unrelated write cleared collect".into());
        }
    }
    cache.hydrate_journal_events(&[write(RUN, collector, source_bytes)?])?;
    let after = cache.checkpoint_v1();
    if !after.entries.is_empty()
        || !after.lineages.is_empty()
        || after.total_items_consumed != 2
        || after.total_pages_delivered != 2
    {
        return Err(format!("unexpected terminal cache {after:?}").into());
    }
    Ok(())
}

#[test]
fn strict_process_exit_between_terminal_next_and_finish() -> TestResult {
    const CHILD_DB: &str = "VB_244_STRICT_CHILD_DB";
    const CRASH: i32 = 83;
    let source = nested_source("for_each", "collect")?;
    let prepared = prepare(
        &source,
        &[SlotValue::I64(3), SlotValue::I64(5)],
        &[Taint::Secret, Taint::DerivedFromSecret],
    )?;
    let leaf = leaf_step(&prepared.workflow)?;
    if let Some(path) = std::env::var_os(CHILD_DB) {
        let journal = Arc::new(FjallJournal::open(std::path::Path::new(&path), None)?);
        journal.commit_run_submission(&prepared.submission, RuntimePolicy::Strict)?;
        let mut runtime = strict(journal)?;
        runtime.activate_owned_submission(RUN, prepared.source_digest)?;
        for _ in 0..128 {
            runtime.tick_all()?;
            let live = runtime.inspect_run_state(RUN)?;
            if let Some(K::CollectFinish { collector_slot }) =
                prepared.workflow.node(live.frame.pc()).map(|n| &n.kind)
            {
                let cache = live.collect_states.checkpoint_v1();
                if cache.total_pages_delivered != 2
                    || !cache.entries.is_empty()
                    || !cache.lineages.is_empty()
                    || live.frame.read_taint(*collector_slot)? != Taint::Secret
                {
                    return Err("invalid crash cut".into());
                }
                // No Rust destructors, graceful shutdown or journal close.
                std::process::exit(CRASH);
            }
        }
        return Err("terminal next not reached".into());
    }
    let directory = tempfile::tempdir()?;
    let child = std::process::Command::new(std::env::current_exe()?)
        .args([
            "--exact",
            "collect_lifetime::strict_process_exit_between_terminal_next_and_finish",
        ])
        .env(CHILD_DB, directory.path())
        .output()?;
    if child.status.code() != Some(CRASH) {
        return Err(format!("child did not reach crash point: {child:?}").into());
    }
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    let events = journal.events_for_run_full(RUN)?;
    let cache =
        vb_runtime::primitives::collect::hydrate_collect_states_from_recovered_journal(&events)?
            .checkpoint_v1();
    if !cache.entries.is_empty()
        || !cache.lineages.is_empty()
        || cache.total_items_consumed != 2
        || cache.total_pages_delivered != 2
        || succeeded(&events, leaf) != 2
    {
        return Err(format!("wrong recovered cut: {cache:?}").into());
    }
    let mut runtime = strict(journal.clone())?;
    runtime.recover_and_resume(RUN)?;
    for _ in 0..128 {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    if runtime.counters_snapshot().runs_completed != 1
        || succeeded(&journal.events_for_run_full(RUN)?, leaf) != 4
    {
        return Err("process recovery skipped or repeated work".into());
    }
    Ok(())
}
