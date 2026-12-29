use super::{finalize_pristine_resume, matching_completion, recover_pristine_once};
use std::{
    num::{NonZeroU16, NonZeroUsize},
    sync::Arc,
};
use vb_core::{RunId, RuntimePolicy, capability::CapabilitySet};
use vb_runtime::{journal::StorageRuntimeJournal, runtime::Runtime, shard::ShardConfig};
use vb_storage::{FjallJournal, JournalEvent};

type ResultOf<T> = Result<T, Box<dyn std::error::Error>>;
const SOURCE: &str = "version: velvet-ballistics/v1\nname: pristine\nwhen: {manual: {}}\nsteps:\n  - id: first\n    set: {output: answer, value: '42'}\n  - id: done\n    finish: {result: answer}\n";

fn runtime(journal: &Arc<FjallJournal>) -> ResultOf<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            ..Default::default()
        },
        StorageRuntimeJournal::shared_strict(journal.clone()),
    )
    .map_err(|e| e.to_string())?)
}

fn trace(terminal: bool, queued: bool, shared: bool) -> ResultOf<String> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("journal");
    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let plan = vb_compile::compile_workflow(SOURCE.as_bytes()).map_err(|e| format!("{e:?}"))?;
    vb_storage::submit_artifact(&journal, &plan, RuntimePolicy::Strict)?;
    let run = RunId::new(9);
    let mut writer = runtime(&journal)?;
    writer
        .admit_compiled_submission(run, plan.clone(), &[], CapabilitySet::empty(), &[])
        .map_err(|e| e.to_string())?;
    writer
        .persist_admitted_run(run)
        .map_err(|e| e.to_string())?;
    if terminal {
        writer.tick_all().map_err(|e| e.to_string())?;
    }
    drop(writer);
    let before = journal.events_for_run_full(run)?;
    let mut reader = runtime(&journal)?;
    let (receipt, mut failure) = match recover_pristine_once(&mut reader, run) {
        Ok(candidate) => (candidate, None),
        Err(e) if e.starts_with("pristine recovery requires a boundary-free product:") => {
            (None, Some(e))
        }
        Err(e) => return Err(e.into()),
    };
    let counts = reader.counters_snapshot();
    check_assert_eq!(counts.runs_failed, 0);
    let completed = counts.runs_completed == 1;
    check_assert_eq!(counts.runs_completed, u64::from(!terminal));
    check_assert_eq!(
        matching_completion(receipt, completed, run, NonZeroU16::MIN).is_some(),
        !terminal
    );
    if terminal {
        check_assert_eq!(journal.events_for_run_full(run)?, before);
    }
    let primary = failure.clone();
    let other = RunId::new(10);
    if queued {
        reader
            .submit_compiled(other, plan)
            .map_err(|e| e.to_string())?;
    }
    let held = shared.then(|| journal.clone());
    let weak = Arc::downgrade(&journal);
    finalize_pristine_resume(reader, journal, completed, &mut failure);
    check_assert_eq!(weak.strong_count(), usize::from(shared));
    drop(held);
    let reopened = FjallJournal::open(&path, None)?;
    let durable = reopened.events_for_run_full(run)?;
    check_assert_eq!(
        durable
            .iter()
            .filter(|e| matches!(e, JournalEvent::RunFinished { .. }))
            .count(),
        1
    );
    check_condition!(reopened.events_for_run_full(other)?.is_empty());
    let mut labels = Vec::new();
    for error in failure
        .as_deref()
        .into_iter()
        .flat_map(|e| e.split("; cleanup: "))
    {
        labels.push(match error {
            e if Some(e) == primary.as_deref() => "reject",
            "queued commands remain; shutdown was not driven" => "queue",
            "journal owner survived runtime shutdown" => "owner",
            _ => return Err(error.to_owned().into()),
        });
    }
    Ok(format!(
        "{}{}{}|{}|{}",
        u8::from(terminal),
        u8::from(queued),
        u8::from(shared),
        u8::from(completed),
        labels.join("+")
    ))
}

#[test]
fn pristine_resume_replays_tlc_edges() -> ResultOf<()> {
    let mut rows = Vec::new();
    for terminal in [false, true] {
        for queued in [false, true] {
            for shared in [false, true] {
                rows.push(trace(terminal, queued, shared)?);
            }
        }
    }
    check_assert_eq!(
        rows.join("\n"),
        include_str!("../../../tests/fixtures/pristine_resume.txt").trim_end()
    );
    Ok(())
}
