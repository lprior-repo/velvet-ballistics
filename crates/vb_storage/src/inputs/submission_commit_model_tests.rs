//! `specs/tla/SubmissionCommit.tla`, path by path. Every path has its own database.

use super::power_loss::{Ends, Own};
use super::submission_tests::submission;
use super::*;
use crate::journal::artifact_acceptance::LAST_ISSUED_KEY;
use crate::{
    AcceptedArtifact, EventSeq, IndexStatusState, JournalEvent, RetainedRunInputs, RunHeaderRecord,
    WorkflowSourceRecord,
};
use std::collections::BTreeSet;
use vb_core::{RuntimePolicy, WorkflowId};

#[path = "../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;
use tlc_paths::{Check, replay};

const RUN: RunId = RunId::new(7);
const ORIGIN: u64 = 123;

struct Store {
    journal: FjallJournal,
    ends: Ends,
    own: Own,
    /// The policy of the run that was submitted last.
    policy: RuntimePolicy,
}

fn source() -> WorkflowSourceRecord {
    let source = b"original source fixture".to_vec();
    WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes(blake3::hash(&source).into()),
        source,
    }
}

/// The run of the fixture with its inputs in a value store of their own.
fn owned() -> Check<RunSubmission> {
    let workflow = super::tests::workflow()?;
    let artifact =
        crate::admission::prepare_compiled_artifact(&workflow, RuntimePolicy::Strict, &[])?;
    let limit = workflow.resource_contract().max_slots;
    let bundle = vb_core::root_bundle::OwnedRootBundle::new(
        Box::from([(SlotIdx::new(0), SlotValue::I64(73), vb_core::Taint::Clean)]),
        vb_core::ValueStore::with_max_slots(limit).checkpoint_v1(),
        &workflow,
    )?;
    let source = source();
    let inputs =
        OwnedRunInputsRecordV1::new(RUN, artifact.digest, source.digest, &bundle, &workflow)?;
    let header = RunHeaderRecord {
        run: RUN,
        workflow_id: WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: ORIGIN,
    };
    Ok(RunSubmission::owned(source, artifact, inputs, header)?)
}

fn submit(journal: &FjallJournal, policy: RuntimePolicy) -> Check<Result<(), JournalError>> {
    Ok(journal.commit_run_submission(&submission(policy, 73)?, policy))
}

fn artifact(journal: &FjallJournal, policy: RuntimePolicy) -> Check<Result<(), JournalError>> {
    let workflow = super::tests::workflow()?;
    Ok(crate::submit_artifact_with_contracts(journal, &workflow, policy, &[]).map(|_| ()))
}

fn serve(journal: &FjallJournal, op: &str) -> Check<Result<(), JournalError>> {
    use RuntimePolicy::{Journaled, Relaxed, Strict};
    match op {
        "source" => Ok(journal.put_workflow_source(&source())),
        "compiled" => {
            let workflow = super::tests::workflow()?;
            Ok(crate::admit_compiled_artifact(journal, &workflow).map(|_| ()))
        }
        "artifact" => artifact(journal, Strict),
        "artifact-plain" => artifact(journal, Journaled),
        "refuse-artifact" => {
            journal.fail_next_batch_commit_for_test();
            artifact(journal, Strict)
        }
        "unsynced-artifact" => {
            journal.fail_next_persist_for_test();
            artifact(journal, Strict)
        }
        "run-relaxed" => submit(journal, Relaxed),
        "run-plain" => submit(journal, Journaled),
        "run-strict" => submit(journal, Strict),
        "run-owned" => Ok(journal.commit_run_submission(&owned()?, Strict)),
        "refuse-run" => {
            journal.fail_next_batch_commit_for_test();
            submit(journal, Strict)
        }
        other => Err(format!("op {other}").into()),
    }
}

fn journal_has_no_run(journal: &FjallJournal) -> Check<bool> {
    Ok(journal.run_header(RUN)?.is_none())
}

/// What recovery reads of the run, field by field: the header, the inputs and the
/// four rows of its admission.
fn assert_run(store: &Store) -> Check {
    let Some(header) = store.journal.run_header(RUN)? else {
        return Ok(());
    };
    let workflow = super::tests::workflow()?;
    assert_eq!(
        header,
        RunHeaderRecord {
            run: RUN,
            workflow_id: WorkflowId::new(0),
            compiled_digest: workflow.digest(),
            status: 0,
            accepted_at_ms: ORIGIN,
        }
    );
    let rows = store.journal.events_for_run_full(RUN)?;
    if store.policy == RuntimePolicy::Relaxed {
        assert_eq!(rows, []);
        return Ok(());
    }
    let [accepted, admission, compatibility, origin] = rows.as_slice() else {
        return Err(format!("admission rows {rows:?}").into());
    };
    let at = EventSeq::new;
    assert_eq!(
        (accepted, origin),
        (
            &JournalEvent::RunAccepted {
                run: RUN,
                seq: at(0),
                workflow: workflow.digest(),
            },
            &JournalEvent::RunBudgetOriginEvent {
                run: RUN,
                seq: at(3),
                started_millis: ORIGIN,
            }
        )
    );
    let JournalEvent::RunAdmissionBudget {
        run: RUN,
        seq,
        artifact_digest,
        input_digest,
        policy_pin,
        granted_capabilities,
        policy,
        budget,
    } = admission
    else {
        return Err(format!("admission {admission:?}").into());
    };
    let record = store
        .journal
        .compiled_ir(*artifact_digest)?
        .ok_or("the admission names no stored artifact")?;
    let artifact: AcceptedArtifact = postcard::from_bytes(&record.ir)?;
    let stored =
        store
            .journal
            .retained_run_inputs(RUN, *artifact_digest, source().digest, &workflow)?;
    let slot = SlotIdx::new(0);
    let inputs = match stored.ok_or("the inputs belong to another artifact")? {
        RetainedRunInputs::Scalar(record) => {
            assert_eq!(record.inputs(), &[(slot, SlotValue::I64(73))]);
            record.input_digest()
        }
        RetainedRunInputs::Owned(record) => record.input_digest(),
    };
    assert_eq!((*seq, *policy), (at(1), store.policy));
    let whole = vb_core::AggregateResourceBudget::from_workflow(&workflow)?;
    assert_eq!(*budget, whole);
    assert_eq!(*input_digest, crate::RunInputBinding::Digest(inputs));
    assert_eq!(
        *policy_pin,
        crate::RunPolicyPin::Pinned(artifact.policy_digest)
    );
    assert_eq!(*granted_capabilities, vb_core::CapabilitySet::empty());
    assert!(matches!(
        compatibility,
        JournalEvent::CompatibilityDecisionEvent { run: RUN, seq, decision }
            if *seq == at(2) && decision.authorize_live_effect().is_ok()
    ));
    Ok(())
}

fn mark(seen: bool, code: char) -> char {
    if seen { code } else { '-' }
}

/// `source|numbers, numbered artifacts, plain compiled form|the parts of the run`
fn seen(journal: &FjallJournal) -> Check<String> {
    let workflow = super::tests::workflow()?;
    let kept = journal.workflow_source(source().digest)?;
    assert!(kept.as_ref().is_none_or(|kept| *kept == source()));
    let last = match journal.artifact_acceptance.get(LAST_ISSUED_KEY)? {
        Some(value) => u64::from_be_bytes(value.as_ref().try_into()?),
        None => 0,
    };
    let (mut numbers, mut digests, mut plain) = (BTreeSet::new(), Vec::new(), false);
    for row in journal.compiled_ir.iter() {
        let (key, _) = row.into_inner()?;
        let digest = WorkflowDigest::from_bytes(key[key.len() - 32..].try_into()?);
        let record = journal.compiled_ir(digest)?.ok_or("compiled form")?;
        match postcard::from_bytes::<AcceptedArtifact>(&record.ir) {
            Ok(artifact) if artifact.digest == digest => {
                assert!(
                    numbers.insert(artifact.accepted_at_seq.get()),
                    "number twice"
                );
                digests.push(digest);
            }
            _ => plain = true,
        }
    }
    assert!(numbers.iter().all(|number| (1..=last).contains(number)));
    let inputs = journal
        .run_inputs
        .contains_key(crate::keys::run_header_key(RUN)?)?;
    let readable = digests.iter().any(|digest| {
        let read = journal.retained_run_inputs(RUN, *digest, source().digest, &workflow);
        matches!(read, Ok(Some(_)))
    });
    assert_eq!(readable, inputs, "the inputs name an artifact in the store");
    let by_workflow = crate::keys::index_workflow_key(WorkflowId::new(0), RUN)?;
    let by_status = crate::keys::index_status_key(IndexStatusState::Submitted, ORIGIN, RUN)?;
    let rows = journal.events_for_run_full(RUN)?.len();
    assert!(matches!(rows, 0 | 4), "{rows} admission rows");
    Ok(format!(
        "{}|{last}{}{}|{}{}{}{}{}",
        mark(kept.is_some(), 'S'),
        numbers.len(),
        mark(plain, 'D'),
        mark(inputs, 'I'),
        mark(journal.run_header(RUN)?.is_some(), 'H'),
        mark(journal.has_workflow_index_entry(by_workflow)?, 'W'),
        mark(journal.has_status_index_entry(by_status)?, 'X'),
        mark(rows == 4, 'A')
    ))
}

fn step(mut store: Store, op: &str) -> Check<(Store, String)> {
    let reply = if op == "lose1" {
        let (own, journal, ends) = store.own.lose(&store.journal, &store.ends, 1)?;
        store = Store {
            journal,
            ends,
            own,
            ..store
        };
        "-"
    } else {
        if journal_has_no_run(&store.journal)? {
            store.policy = match op {
                "run-relaxed" => RuntimePolicy::Relaxed,
                "run-plain" => RuntimePolicy::Journaled,
                _ => RuntimePolicy::Strict,
            };
        }
        match serve(&store.journal, op)? {
            Ok(()) => "Ok",
            Err(JournalError::RunAlreadyExists) => "Exists",
            Err(JournalError::Fjall(_) | JournalError::StrictDurabilityFailed) => "Failed",
            Err(error) => return Err(error.into()),
        }
    };
    store.ends.note(&store.journal)?;
    let seen = seen(&store.journal)?;
    assert_run(&store)?;
    let unsynced = store.ends.unsynced(&store.journal);
    Ok((store, format!("{reply}|{seen}|{unsynced}")))
}

#[test]
fn submission_commit_replays_every_tlc_path() -> Check {
    let start = || {
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(dir.path(), None)?;
        let ends = Ends::new(&journal)?;
        let own = Own::new(dir);
        let policy = RuntimePolicy::Strict;
        Ok(Store {
            journal,
            ends,
            own,
            policy,
        })
    };
    let paths = include_str!("../../tests/fixtures/submission_commit.txt");
    assert_eq!(replay(paths, start, step)?, 252);
    Ok(())
}
