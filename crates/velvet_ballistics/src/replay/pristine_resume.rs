mod cleanup;
mod outcome;
mod tail;

use vb_runtime::runtime::Runtime;
use vb_storage::FjallJournal;

use crate::app_impl::prelude::*;
use crate::run_compiled_runtime::completion_output::{
    completion_after_execution, matching_completion,
};
use vb_runtime::runtime::completion_observation::{
    CompletionObservation, CompletionObservationSlot,
};

pub(super) fn pristine_resume_candidate(error: &vb_core::errors::CoreError) -> bool {
    matches!(
        error,
        vb_core::errors::CoreError::LifecycleDuplicateRequest {
            command: Some("resume"),
            ..
        } | vb_core::errors::CoreError::LifecycleInvalidTransition {
            command: Some("resume"),
            ..
        }
    )
}

pub(super) fn select_pristine_resume(
    run: vb_core::RunId,
    original: vb_core::errors::CoreError,
    events: Result<Vec<vb_storage::JournalEvent>, vb_storage::JournalError>,
) -> Result<(), vb_core::errors::CoreError> {
    if pristine_resume_candidate(&original)
        && let Ok(events) = events
        && let [accepted, admission, tail @ ..] = events.as_slice()
        && let vb_storage::JournalEvent::RunAccepted {
            run: owner, seq, ..
        } = accepted
        && *owner == run
        && seq.get() == 0
        && bound_admission(run, admission)
        && tail::pristine_tail(run, tail)
    {
        return Ok(());
    }
    Err(original)
}

fn bound_admission(run: vb_core::RunId, event: &vb_storage::JournalEvent) -> bool {
    use vb_storage::{JournalEvent, RunInputBinding, RunPolicyPin};
    matches!(
        event,
        JournalEvent::RunAdmissionBudget {
            run: admitted,
            seq: second,
            policy: vb_core::RuntimePolicy::Strict | vb_core::RuntimePolicy::Journaled,
            input_digest: RunInputBinding::Digest(_),
            policy_pin: RunPolicyPin::Pinned(_),
            ..
        } if *admitted == run && second.get() == 1
    )
}

fn recover_pristine_once(
    runtime: &mut vb_runtime::runtime::Runtime,
    run: vb_core::RunId,
) -> Result<Option<CompletionObservation>, String> {
    use vb_runtime::recovery::{RecoveredRunBoundaryKind, RuntimeRecoveryProduct};
    match runtime
        .recover_product(run)
        .map_err(|error| format!("recovery: {error}"))?
    {
        RuntimeRecoveryProduct::Resumable(product)
            if product.boundary_kind() == RecoveredRunBoundaryKind::None => {}
        other => {
            return Err(format!(
                "pristine recovery requires a boundary-free product: {other:?}"
            ));
        }
    }
    runtime
        .recover_and_resume(run)
        .map_err(|error| format!("recovery activation: {error}"))?;
    let mut slots = [CompletionObservationSlot::default()];
    let observed = runtime
        .tick_all_observed(&mut slots)
        .map_err(|error| format!("observation preflight: {error:?}"))?;
    let [slot] = slots;
    completion_after_execution(observed, slot).map_err(|error| format!("runtime tick: {error}"))
}

fn retain_resume_failure(failure: &mut Option<String>, detail: String) {
    match failure {
        Some(primary) => {
            primary.push_str("; cleanup: ");
            primary.push_str(&detail);
        }
        None => *failure = Some(detail),
    }
}

fn finalize_pristine_resume(
    mut runtime: vb_runtime::runtime::Runtime,
    journal: Arc<vb_storage::FjallJournal>,
    completed: bool,
    failure: &mut Option<String>,
) {
    cleanup::shutdown(&mut runtime, completed, failure);
    drop(runtime);
    cleanup::close_journal(journal, failure);
}

fn stored_policy(journal: &FjallJournal, run: vb_core::RunId) -> vb_core::RuntimePolicy {
    journal
        .events_for_run(run)
        .ok()
        .and_then(|events| {
            events.into_iter().find_map(|event| match event {
                vb_storage::JournalEvent::RunAdmission { policy, .. }
                | vb_storage::JournalEvent::RunAdmissionBudget { policy, .. } => Some(policy),
                _ => None,
            })
        })
        .unwrap_or(vb_core::RuntimePolicy::Strict)
}

fn resume_runtime(
    journal: &Arc<FjallJournal>,
    run: vb_core::RunId,
) -> vb_runtime::RuntimeResult<Runtime> {
    let policy = stored_policy(journal, run);
    let config = vb_runtime::shard::ShardConfig {
        policy,
        ..vb_runtime::shard::ShardConfig::default()
    };
    let shared = match policy {
        vb_core::RuntimePolicy::Strict => {
            vb_runtime::journal::StorageRuntimeJournal::shared_strict(Arc::clone(journal))
        }
        _ => vb_runtime::journal::StorageRuntimeJournal::shared_journaled(Arc::clone(journal)),
    };
    Runtime::new(NonZeroUsize::MIN, config, shared)
}

fn install_secrets(runtime: &mut Runtime, journal: &Arc<FjallJournal>, run: vb_core::RunId) {
    if let Ok(events) = journal.events_for_run_full(run)
        && let Some(admission) = vb_runtime::recovery::hydrate_run_admission_from_events(&events)
    {
        crate::run_compiled_runtime::secret_presence::install_stored(
            runtime,
            Arc::clone(journal),
            admission.artifact_digest(),
        );
    }
}

fn execute(
    mut runtime: Runtime,
    journal: Arc<FjallJournal>,
    run: vb_core::RunId,
) -> Result<outcome::Outcome, String> {
    install_secrets(&mut runtime, &journal, run);
    let (candidate, mut failure) = match recover_pristine_once(&mut runtime, run) {
        Ok(candidate) => (candidate, None),
        Err(error) => (None, Some(error)),
    };
    let counters = runtime.counters_snapshot();
    let completed = counters.runs_completed == 1 && counters.runs_failed == 0;
    let completion = matching_completion(candidate, completed, run, core::num::NonZeroU16::MIN);
    let outcome = outcome::Outcome::new(counters, completion, completed);
    finalize_pristine_resume(runtime, journal, completed, &mut failure);
    match failure {
        Some(error) => Err(error),
        None => Ok(outcome),
    }
}

pub(super) fn run_pristine_resume(
    run_id: &str,
    run: vb_core::RunId,
    journal: vb_storage::FjallJournal,
    output: OutputFormat,
) -> ExitCode {
    let journal = Arc::new(journal);
    let runtime = match resume_runtime(&journal, run) {
        Ok(runtime) => runtime,
        Err(error) => {
            crate::run_compiled_runtime::report_runtime_error(
                format_args!("resume runtime construction failed: {error}"),
                output,
            );
            return CliExitCode::RuntimeFailed.into();
        }
    };
    match execute(runtime, journal, run) {
        Ok(outcome) => outcome.emit(run_id, output),
        Err(error) => {
            crate::run_compiled_runtime::report_runtime_error(
                format_args!("resume runtime: {error}"),
                output,
            );
            CliExitCode::RuntimeFailed.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::pristine_resume_tests as cases;
    use vb_core::RunId;

    // Exercise the same admission and error checks at the largest representable run ID.

    #[test]
    fn rejected_pristine_routes_keep_the_exact_original_error() -> Result<(), String> {
        cases::check_rejected_pristine_routes_keep_the_exact_original_error(RunId::new(u64::MAX))
    }

    #[test]
    fn pristine_selector_rejects_each_run_and_sequence_mismatch() -> Result<(), String> {
        cases::check_pristine_selector_rejects_each_run_and_sequence_mismatch(RunId::new(u64::MAX))
    }

    #[test]
    fn pristine_selector_requires_resume_command_for_both_candidate_errors() -> Result<(), String> {
        cases::check_pristine_selector_requires_resume_command_for_both_candidate_errors(
            RunId::new(u64::MAX),
        )
    }

    #[test]
    fn pristine_selector_rejects_reordered_and_single_headers() -> Result<(), String> {
        cases::check_pristine_selector_rejects_reordered_and_single_headers(RunId::new(u64::MAX))
    }

    #[test]
    fn pristine_selector_rejects_missing_zero_and_duplicate_origins() -> Result<(), String> {
        cases::check_pristine_selector_rejects_missing_zero_and_duplicate_origins(RunId::new(
            u64::MAX,
        ))
    }

    #[test]
    fn pristine_selector_rejects_unbound_input_and_unverified_policy() -> Result<(), String> {
        cases::check_pristine_selector_rejects_unbound_input_and_unverified_policy(RunId::new(
            u64::MAX,
        ))
    }
}

#[cfg(test)]
#[path = "pristine_resume_compat_tests.rs"]
mod compatibility_tests;

#[cfg(test)]
mod model;
