use super::super::{Binding, bindings};
use super::TestResult;

// Pin the measured production IDs, not the broader census keys that can assign them.
const OWNERS: [(&str, &str, &str); 12] = [
    (
        "vb_runtime/recovery/full/pending/rows.rs::PendingTickets::refuse",
        "PendingOutput",
        "pending_output_replays_tlc_recovery",
    ),
    (
        "vb_runtime/recovery/image.rs::head",
        "RunImage",
        "runtime::tests::scenarios::checkpoint_differential::run_image_model::run_image_paths_match_tlc",
    ),
    (
        "vb_runtime/recovery/image.rs::take",
        "RunImage",
        "runtime::tests::scenarios::checkpoint_differential::run_image_model::run_image_paths_match_tlc",
    ),
    (
        "vb_runtime/shard/fencing.rs::FencingTokens::reserve_failed",
        "DelayedRetry",
        "runtime::tests::scenarios::delayed_retry_model::delayed_retry_replays_every_tlc_path",
    ),
    (
        "vb_runtime/shard/lifecycle/chunk_001/recover.rs::recover_phases::Shard::restore_refused_terminal",
        "TerminalRollback",
        "runtime::tests::scenarios::delayed_retry_model::terminal_rollback::terminal_rollback_replays_every_tlc_outcome",
    ),
    (
        "vb_runtime/shard/types/run_aggregate_terminal.rs::RunAggregate::restore_terminal_position",
        "TerminalRollback",
        "runtime::tests::scenarios::delayed_retry_model::terminal_rollback::terminal_rollback_replays_every_tlc_outcome",
    ),
    (
        "vb_storage/batch/putters/checkpoint.rs::JournalWriteBatch < 'j >::delete_checkpoints",
        "TerminalCheckpointBatch",
        "terminal_checkpoint_batch_replays_tlc_cuts",
    ),
    (
        "vb_storage/continuation_carrier/budget.rs::ComponentAllowance < '_ >::drop",
        "CarrierLoan",
        "continuation_carrier::loan_tests::carrier_loan_replays_tlc_lifecycle",
    ),
    (
        "vb_storage/continuation_carrier/budget.rs::ContinuationCarrierBudget::component_allowance",
        "CarrierLoan",
        "continuation_carrier::loan_tests::carrier_loan_replays_tlc_lifecycle",
    ),
    (
        "vb_core/frame/handled_failure_rearm.rs::RunFrame::rearm_handled_failure",
        "HandlerRearm",
        "engine::drive::tests::cat_handled_rearm::handler_rearm_replays_tlc_ownership",
    ),
    (
        "vb_storage/recovery/complete_scalar/driver/image.rs::RunReplay < 'a >::grant",
        "RetryAttemptRecovery",
        "every_modelled_history_recovers_the_state_the_live_run_held",
    ),
    (
        "vb_storage/recovery/complete_scalar/driver/image.rs::RunReplay < 'a >::take_collect_snapshots",
        "CollectDrive",
        "collect_checkpoint_replays_only_the_unconsumed_slot_evidence",
    ),
];

fn check_owners(measured: &[Binding]) -> TestResult {
    for (source, model, selector) in OWNERS {
        let mut matches = measured.iter().filter(|entry| entry.source_id == source);
        let owner = matches
            .next()
            .ok_or_else(|| format!("missing replay for {source}"))?;
        if matches.next().is_some() {
            return Err(format!("multiple replay owners for {source}").into());
        }
        if owner.model != model {
            return Err(format!("{source}: expected model {model}, got {}", owner.model).into());
        }
        if owner.verification != selector {
            return Err(format!(
                "{source}: expected replay {selector}, got {}",
                owner.verification
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn production_replays_have_exact_owners() -> TestResult {
    check_owners(&bindings(crate::runner::root())?)
}
