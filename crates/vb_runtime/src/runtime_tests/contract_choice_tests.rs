use crate::journal::StorageRuntimeJournal;
use proptest::prelude::*;
use vb_storage::{AcceptedArtifact, FjallJournal};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Workflows that differ in their name only, so that their artifacts lie in another order.
fn named(name: &str) -> Check<vb_core::CompiledWorkflow> {
    let mut parts = action_then_finish_workflow().ok_or("workflow")?.to_parts();
    let action = parts.nodes.first_mut().ok_or("no action")?;
    action.kind = CompiledNodeKind::Do {
        action: ActionId::new(0),
        input: SlotIdx::ZERO,
    };
    parts.name = name.into();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

fn contract(timeout_ms: u64) -> ActionContract {
    ActionContract {
        required_capabilities: Box::default(),
        timeout_ms,
        ..action_contract(ActionId::new(0), 1, 1)
    }
}

fn submit(
    runtime: &mut Runtime,
    run: RunId,
    workflow: &vb_core::CompiledWorkflow,
    timeout_ms: u64,
) -> crate::RuntimeResult<()> {
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow.clone(),
        Box::from([(SlotIdx::ZERO, SlotValue::I64(42))]),
        CapabilitySet::empty(),
        Box::from([contract(timeout_ms)]),
    )?;
    runtime.tick_all().map(|_| ())
}

fn admitted(runtime: &Runtime, run: RunId) -> Option<WorkflowDigest> {
    let admission = runtime.shards[0].run_state_get(run)?.admission.as_ref()?;
    Some(admission.artifact_digest())
}

/// Accepts one workflow once for each entry, and then submits a run with every contract
/// under every policy.
fn check(name: &str, accepted: &[(u64, bool)]) -> Check {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let policy = |strict| match strict {
        true => RuntimePolicy::Strict,
        false => RuntimePolicy::Journaled,
    };
    let workflow = named(name)?;
    let artifacts = accepted
        .iter()
        .map(|&(timeout, strict)| {
            let contracts = [contract(timeout)];
            vb_storage::submit_artifact_with_contracts(&db, &workflow, policy(strict), &contracts)
        })
        .collect::<Result<Vec<AcceptedArtifact>, _>>()?;
    for strict in [true, false] {
        let config = ShardConfig {
            policy: policy(strict),
            max_active_runs: 8,
            ..runtime_config()
        };
        let journal = StorageRuntimeJournal::shared_strict(db.clone());
        let mut runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
        for timeout in 1..=4 {
            let run = RunId::new(timeout * 2 + u64::from(strict));
            let submitted = submit(&mut runtime, run, &workflow, timeout);
            let wanted = accepted
                .iter()
                .rposition(|entry| *entry == (timeout, strict))
                .and_then(|at| artifacts.get(at));
            let seen = admitted(&runtime, run);
            if seen != wanted.map(|artifact| artifact.digest) || submitted.is_ok() != seen.is_some()
            {
                return Err(
                    format!("{name} {accepted:?} {timeout} {strict}: {submitted:?}").into(),
                );
            }
            let other_contract = accepted.iter().any(|entry| entry.1 == strict);
            if seen.is_none() && other_contract {
                check_condition!(
                    matches!(
                        submitted,
                        Err(RuntimeError::AdmissionActionAbiDigestMismatch { .. })
                    ),
                    "{submitted:?}"
                );
            }
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn a_run_is_admitted_with_the_last_artifact_of_its_policy_and_contracts(
        name in "[a-z]{1,8}",
        accepted in prop::collection::vec((1_u64..=4, any::<bool>()), 1..7),
    ) {
        check(&name, &accepted).map_err(|error| TestCaseError::fail(error.to_string()))?;
    }
}
