use super::*;
use vb_core::StepIdx;
use vb_storage::EventSeq;

fn records() -> Result<Vec<String>, String> {
    [(0, 1), (1, 5), (2, 3), (3, 7)]
        .into_iter()
        .map(|(seq, step)| {
            encode(&JournalEvent::StepStarted {
                run: RunId::new(42),
                seq: EventSeq::new(seq),
                step: StepIdx::new(step),
                attempt: 1,
            })
        })
        .collect()
}

#[test]
fn divergent_run_is_portable_and_replayable_without_the_database() -> Result<(), String> {
    let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
    let journal = JournalSource::Records(records()?);
    let root = directory.path();
    let signature = "step 3 executed before previous step 5";
    let result = run(root, signature, "42", &journal, true)?;
    velvet_ballistics_workspace_tests::ensure!(result.pass, "{}", result.report)?;
    let file = root.join("repros/workflow-42.yaml");
    let repro = super::super::super::load(&file, DocKind::Repro)?;
    velvet_ballistics_workspace_tests::try_assert_eq!(repro.db, None)?;
    let reduced = repro.events.as_ref().ok_or("missing records")?;
    let events = decode(reduced, RunId::new(42))?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        events.iter().map(|e| e.seq().get()).collect::<Vec<_>>(),
        [1, 2]
    )?;
    let replay = super::super::run(root, &repro.signature, &repro.subject()?)?;
    velvet_ballistics_workspace_tests::ensure!(replay.pass)?;
    velvet_ballistics_workspace_tests::ensure!(
        run(root, signature, "42", &journal, true).is_err()
    )?;
    velvet_ballistics_workspace_tests::try_assert_eq!(
        super::super::super::load(&file, DocKind::Repro)?,
        repro
    )?;
    Ok(())
}

#[test]
fn unrelated_failures_and_foreign_records_cannot_publish_a_repro() -> Result<(), String> {
    let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
    let journal = JournalSource::Records(records()?);
    let root = directory.path();
    velvet_ballistics_workspace_tests::ensure!(
        !run(root, "bad digest", "42", &journal, true)?.pass
    )?;
    velvet_ballistics_workspace_tests::ensure!(run(root, "step", "41", &journal, true).is_err())?;
    velvet_ballistics_workspace_tests::ensure!(
        run(
            root,
            "step",
            "42",
            &JournalSource::Records(vec!["abcdef".to_owned()]),
            true
        )
        .is_err()
    )?;
    velvet_ballistics_workspace_tests::ensure!(!root.join("repros").exists())?;
    Ok(())
}
