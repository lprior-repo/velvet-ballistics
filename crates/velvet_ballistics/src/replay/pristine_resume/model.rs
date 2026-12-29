use super::{
    finalize_pristine_resume, install_secrets, matching_completion, recover_pristine_once,
};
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

fn secret_trace(available: bool) -> ResultOf<String> {
    use vb_runtime::runtime::completion_observation::CompletionValueObservation;
    let key = if available {
        "PATH"
    } else {
        "VB_PRISTINE_ABSENT_TEST_BINDING"
    };
    check_assert_eq!(std::env::var_os(key).is_some(), available);
    let source = format!(
        "version: velvet-ballistics/v1\nname: pristine_secret\nwhen: {{manual: {{}}}}\nsecrets: {{token: {key}}}\nsteps:\n  - id: done\n    finish: {{result: '$secrets.token'}}\n"
    );
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("journal");
    let run = RunId::new(19);
    {
        let journal = Arc::new(FjallJournal::open(&path, None)?);
        let plan = vb_compile::compile_workflow(source.as_bytes()).map_err(|e| format!("{e:?}"))?;
        vb_storage::submit_artifact(&journal, &plan, RuntimePolicy::Strict)?;
        let mut writer = runtime(&journal)?;
        writer.set_available_secret_names(vec![key.into()].into_boxed_slice());
        writer.admit_compiled_submission(run, plan, &[], CapabilitySet::empty(), &[])?;
        writer.persist_admitted_run(run)?;
    }
    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let before = journal.events_for_run_full(run)?;
    let mut reader = runtime(&journal)?;
    install_secrets(&mut reader, &journal, run);
    let (receipt, error) = match recover_pristine_once(&mut reader, run) {
        Ok(Some(receipt)) => {
            check_assert_eq!(receipt.run, run);
            check_assert_eq!(receipt.result, CompletionValueObservation::Restricted);
            (true, "")
        }
        Err(e) if e == "recovery: SECRET_UNAVAILABLE: secret requirement unavailable" => {
            check_assert_eq!(journal.events_for_run_full(run)?, before);
            (false, "secret")
        }
        other => return Err(format!("unexpected secret recovery: {other:?}").into()),
    };
    check_assert_eq!(
        reader.counters_snapshot().runs_completed,
        u64::from(receipt)
    );
    let mut failure = None;
    finalize_pristine_resume(reader, journal, receipt, &mut failure);
    check_assert_eq!(failure, None);
    Ok(format!(
        "secret{}|{}|{error}",
        u8::from(available),
        u8::from(receipt)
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
    rows.push(secret_trace(false)?);
    rows.push(secret_trace(true)?);
    check_assert_eq!(
        rows.join("\n"),
        include_str!("../../../tests/fixtures/pristine_resume.txt").trim_end()
    );
    Ok(())
}
