#![forbid(unsafe_code)]

use super::*;
use crate::journal::StorageRuntimeJournal;
use crate::runtime::Runtime;
use crate::shard::ShardConfig;
use std::num::{NonZeroU64, NonZeroUsize};
use std::sync::Arc;
use vb_core::RuntimePolicy;
use vb_core::ids::{RunId, SlotIdx};
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn waiting_workflow() -> TestResult<CompiledWorkflow> {
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("lifetime-cap-wait"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([
            vb_core::node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: vb_core::ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            vb_core::node(
                StepIdx::new(1),
                CompiledNodeKind::WaitUntil {
                    deadline_slot: SlotIdx::ZERO,
                },
                None,
                Some(StepIdx::new(2)),
            ),
            vb_core::node(
                StepIdx::new(2),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::I64(9_000_000_000_000_000)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

struct RestoreWallClock;

impl Drop for RestoreWallClock {
    fn drop(&mut self) {
        crate::shard::helpers::timer::restore_wall_clock_for_test();
    }
}

#[test]
fn requested_lifetime_cap_is_durable_and_recovers_unchanged()
-> proptest::test_runner::TestCaseResult {
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(100_000);
    let _restore_clock = RestoreWallClock;
    let directory = tempfile::tempdir()?;
    let journal = Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let workflow = waiting_workflow()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    vb_storage::submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Journaled, &[])?;
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Journaled,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(Arc::clone(&journal)),
    )?;
    let run = RunId::new(71_001);
    let requested = NonZeroU64::new(3).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("three-second cap must be nonzero")
    })?;
    runtime.submit_direct_with_lifetime_cap(
        run,
        workflow.clone(),
        vb_core::CapabilitySet::empty(),
        requested,
    )?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let before = journal.events_for_run_full(run)?;
    let started_millis = before
        .iter()
        .find_map(|event| match event {
            vb_storage::JournalEvent::RunBudgetOriginEvent { started_millis, .. } => {
                Some(*started_millis)
            }
            _ => None,
        })
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("durable run lifetime origin missing")
        })?;
    let recorded = before
        .iter()
        .find_map(|event| match event {
            vb_storage::JournalEvent::RunAdmissionBudget { budget, .. } => Some(*budget),
            _ => None,
        })
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("durable admission budget missing")
        })?;
    proptest::prop_assert_eq!(recorded.max_run_time_seconds, requested.get());
    proptest::prop_assert_eq!(
        before
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::RunBudgetOriginEvent { .. }))
            .count(),
        1
    );

    let admission_seq = before
        .iter()
        .find(|event| matches!(event, vb_storage::JournalEvent::RunAdmissionBudget { .. }))
        .map(vb_storage::JournalEvent::seq)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("durable admission sequence missing")
        })?;
    let origin_seq = before
        .iter()
        .find(|event| matches!(event, vb_storage::JournalEvent::RunBudgetOriginEvent { .. }))
        .map(vb_storage::JournalEvent::seq)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("durable origin sequence missing")
        })?;
    let admission_bytes = journal
        .get_event_bytes(run, admission_seq)?
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("raw admission record missing")
        })?;
    let origin_bytes = journal
        .get_event_bytes(run, origin_seq)?
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("raw origin record missing"))?;
    drop(runtime);
    drop(journal);

    let reopened = Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Journaled,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(Arc::clone(&reopened)),
    )?;
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(100_001);
    let product = match runtime.recover_product(run)? {
        crate::recovery::RuntimeRecoveryProduct::Resumable(product) => product,
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected resumable recovery product, got {other:?}"
            )));
        }
    };
    let command = product.into_recover_command();
    proptest::prop_assert_eq!(command.run_started_millis, Some(started_millis));
    let admission = match &command.admission {
        crate::shard::types::RecoveredAdmissionKind::Historical(admission) => admission,
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "cold recovery lost historical admission",
            ));
        }
    };
    proptest::prop_assert_eq!(admission.budget(), Some(recorded));
    proptest::prop_assert_eq!(
        admission.budget().map(|budget| budget.max_run_time_seconds),
        Some(3)
    );
    proptest::prop_assert_eq!(&reopened.events_for_run_full(run)?, &before);
    let actual_admission = reopened.get_event_bytes(run, admission_seq)?;
    proptest::prop_assert_eq!(
        actual_admission.as_deref(),
        Some(admission_bytes.as_slice())
    );
    let actual_origin = reopened.get_event_bytes(run, origin_seq)?;
    proptest::prop_assert_eq!(actual_origin.as_deref(), Some(origin_bytes.as_slice()));
    let pending_before_unavailable = runtime.pending_boundary_snapshot(8);
    let usage_before_unavailable = runtime.usage_snapshot().global_cost_usage();
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ))
    );
    crate::shard::helpers::timer::install_wall_clock_unavailable_for_test();
    proptest::prop_assert!(
        matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { ref reason })
                if reason == "wall_clock_unavailable"
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { ref reason })
                if reason == "wall_clock_unavailable"
        ))
    );
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(100_001);
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ))
    );
    proptest::prop_assert_eq!(&reopened.events_for_run_full(run)?, &before);
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(8),
        pending_before_unavailable
    );
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().global_cost_usage(),
        usage_before_unavailable
    );
    let pending_before_expiry = runtime.pending_boundary_snapshot(8);
    let global_usage_before_expiry = runtime.usage_snapshot().global_cost_usage();
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(103_001);
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ))
    );
    proptest::prop_assert!(
        matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { ref reason })
                if reason == "run_lifetime_expired"
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { ref reason })
                if reason == "run_lifetime_expired"
        ))
    );
    proptest::prop_assert_eq!(&reopened.events_for_run_full(run)?, &before);
    let actual_origin = reopened.get_event_bytes(run, origin_seq)?;
    proptest::prop_assert_eq!(actual_origin.as_deref(), Some(origin_bytes.as_slice()));
    proptest::prop_assert_eq!(
        &runtime.pending_boundary_snapshot(8),
        &pending_before_expiry
    );
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().global_cost_usage(),
        global_usage_before_expiry
    );
    proptest::prop_assert!(
        matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { ref reason })
                if reason == "run_lifetime_expired"
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.recover_product(run),
            Err(RuntimeError::RecoveryCannotResume { ref reason })
                if reason == "run_lifetime_expired"
        ))
    );
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 1)?,
            crate::shard::InspectResponse::NotFound { .. }
        ))
    );
    proptest::prop_assert_eq!(reopened.events_for_run_full(run)?, before);
    proptest::prop_assert_eq!(runtime.pending_boundary_snapshot(8), pending_before_expiry);
    proptest::prop_assert_eq!(
        runtime.usage_snapshot().global_cost_usage(),
        global_usage_before_expiry
    );

    let actual_admission = reopened.get_event_bytes(run, admission_seq)?;
    proptest::prop_assert_eq!(
        actual_admission.as_deref(),
        Some(admission_bytes.as_slice())
    );
    let actual_origin = reopened.get_event_bytes(run, origin_seq)?;
    proptest::prop_assert_eq!(actual_origin.as_deref(), Some(origin_bytes.as_slice()));
    let profile_cap = vb_core::BoundednessPolicy::DEFAULT.absolute_max_run_time_seconds;
    let profile_run = RunId::new(71_002);
    runtime.submit_direct_with_lifetime_cap(
        profile_run,
        workflow.clone(),
        vb_core::CapabilitySet::empty(),
        NonZeroU64::new(profile_cap).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("profile cap must be nonzero")
        })?,
    )?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let profile_events = reopened.events_for_run_full(profile_run)?;
    proptest::prop_assert!(
        profile_events.iter().any(|event| matches!(event,
        vb_storage::JournalEvent::RunAdmissionBudget { budget, .. }
            if budget.max_run_time_seconds == profile_cap)),
        "assertion failed: {}",
        stringify!(profile_events.iter().any(|event| matches!(event,
        vb_storage::JournalEvent::RunAdmissionBudget { budget, .. }
            if budget.max_run_time_seconds == profile_cap)))
    );

    let legacy_run = RunId::new(71_004);
    runtime.submit_direct(legacy_run, workflow.clone())?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(
        reopened
            .events_for_run_full(legacy_run)?
            .iter()
            .any(|event| matches!(
                event,
                vb_storage::JournalEvent::RunAdmissionBudget { budget, .. }
                    if budget.max_run_time_seconds == profile_cap
            )),
        "assertion failed: {}",
        stringify!(
            reopened
                .events_for_run_full(legacy_run)?
                .iter()
                .any(|event| matches!(
                    event,
                    vb_storage::JournalEvent::RunAdmissionBudget { budget, .. }
                        if budget.max_run_time_seconds == profile_cap
                ))
        )
    );

    let over_cap_run = RunId::new(71_003);
    proptest::prop_assert!(
        matches!(
            runtime.submit_direct_with_lifetime_cap(
                over_cap_run,
                workflow,
                vb_core::CapabilitySet::empty(),
                NonZeroU64::new(profile_cap.checked_add(1).ok_or_else(|| {
                    proptest::test_runner::TestCaseError::fail("profile cap overflow")
                })?)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail(
                    "over-profile cap must be nonzero"
                ))?,
            ),
            Err(RuntimeError::AdmissionArtifactInvalid { .. })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.submit_direct_with_lifetime_cap(
                over_cap_run,
                workflow,
                vb_core::CapabilitySet::empty(),
                NonZeroU64::new(profile_cap.checked_add(1).ok_or_else(|| {
                    proptest::test_runner::TestCaseError::fail("profile cap overflow")
                })?)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail(
                    "over-profile cap must be nonzero"
                ))?,
            ),
            Err(RuntimeError::AdmissionArtifactInvalid { .. })
        ))
    );
    proptest::prop_assert_eq!(
        reopened.events_for_run_full(over_cap_run)?,
        Vec::<vb_storage::JournalEvent>::new()
    );
    Ok(())
}
