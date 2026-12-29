#![forbid(unsafe_code)]

use crate::journal::{RuntimeJournal, RuntimeJournalEvent, VolatileRuntimeJournal};
use crate::runtime::Runtime;
use crate::shard::ShardConfig;
use std::sync::{Arc, Mutex};
use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetrySafety, SideEffect,
};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, ConstIdx, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{ConstValue, SlotValue, Taint};
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};

#[cfg(test)]
pub(crate) mod scenarios {
    use super::*;
    use crate::RuntimeError;
    use crate::engine::action::compute_idempotency_key;
    use crate::runtime::RecoveryPrefixEvidence;
    use crate::shard::{
        AskAnswer, InspectResponse, PendingTimerKind, RuntimeState, ShardDirective,
    };
    use crate::trace::TraceEvent;
    use std::num::NonZeroUsize;
    use vb_core::ids::RunId;
    use vb_core::manual_gate::{
        ApproverId, ApproverRole, BoundGateOutcomeRecord, BoundManualGate, GateBinding,
        GateDecision, GateDecisionInput, GateDigest, GateId, GateOutcome, GateOutcomeRecord,
        ManualGate, OperatorTrust, RiskClass, SeparationOfDuties,
    };

    use vb_core::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};

    include!("runtime_tests/helpers_and_recovery_tests.rs");

    include!("runtime_tests/lifecycle_and_routing.rs");

    include!("runtime_tests/quota_recovery_tests.rs");

    include!("runtime_tests/gate_decisions_and_migration.rs");
    include!("runtime_tests/migration_failure_test.rs");
    include!("runtime_tests/gate_bound_decisions.rs");

    include!("runtime_tests/gate_bound_deadline.rs");

    mod gate_lifecycle_model {
        use super::*;
        include!("runtime_tests/gate_lifecycle_model.rs");
    }

    include!("runtime_tests/migrated_run_methods.rs");

    include!("runtime_tests/migration_quota_regressions.rs");
    include!("runtime_tests/migration_lifecycle_regressions.rs");
    include!("runtime_tests/migration_owner_preflight_regressions.rs");
    include!("runtime_tests/migration_pending_route_regressions.rs");
    include!("runtime_tests/migration_route_priority_regressions.rs");

    include!("runtime_tests/counters_scheduler_and_queues.rs");

    mod ownership_model {
        use super::*;
        include!("runtime_tests/ownership_model.rs");
    }

    mod timer_custody {
        use super::*;
        include!("runtime_tests/timer_custody.rs");
    }

    mod admission_ack {
        use super::*;
        include!("runtime_tests/admission_ack.rs");
    }

    mod owned_activation_model {
        use super::*;
        include!("runtime_tests/owned_activation_model.rs");
    }

    #[cfg(not(kani))]
    mod admission_cleanup {
        include!("runtime_tests/admission_cleanup.rs");
    }

    mod submission_model {
        use super::*;
        include!("runtime_tests/submission_model.rs");
        mod admission_stock {
            include!("runtime_tests/admission_stock.rs");
        }
    }

    use crate::runtime::batch_port;

    mod attempt_model {
        use super::*;
        include!("runtime_tests/attempt_model.rs");
    }

    include!("runtime_tests/resource_depth_regressions.rs");

    include!("runtime_tests/scheduler_timers_and_snapshots.rs");

    mod tick_turns {
        use super::*;
        include!("runtime_tests/tick_turns.rs");
    }

    include!("runtime_tests/timer_dst.rs");

    mod ask_lifecycle_model {
        use super::*;
        include!("runtime_tests/ask_lifecycle_model.rs");
    }

    mod emergency_deny_model {
        use super::*;
        include!("runtime_tests/emergency_deny_model.rs");
    }

    mod action_calls_model {
        use super::*;
        include!("shard/action_calls_model.rs");
    }

    mod contract_choice_tests {
        use super::*;
        include!("runtime_tests/contract_choice_tests.rs");
    }

    mod delayed_retry_model {
        use super::*;
        include!("runtime_tests/delayed_retry_model.rs");
        include!("runtime_tests/terminal_retry_rejection.rs");
    }

    mod checkpoint_differential {
        use super::*;
        include!("runtime_tests/checkpoint_differential.rs");
        include!("runtime_tests/checkpoint_worker.rs");
        include!("runtime_tests/checkpoint_histories.rs");
        include!("runtime_tests/recovery_recording.rs");
        include!("runtime_tests/reader_agreement.rs");
        include!("runtime_tests/stored_recovery.rs");
        include!("runtime_tests/checkpoint_restart.rs");
        mod persisted_gate_restart {
            use super::*;
            include!("runtime_tests/persisted_gate_restart.rs");
        }
        mod run_image_model {
            include!("runtime_tests/run_image_model.rs");
        }
        include!("runtime_tests/checkpoint_model.rs");
        include!("runtime_tests/recovery_fold_model.rs");
    }

    mod handler_schedule_model {
        use super::*;
        include!("runtime_tests/handler_schedule_model.rs");
    }

    mod run_isolation_model {
        use super::*;
        include!("runtime_tests/run_isolation_model.rs");
    }

    mod empty_terminal {
        use super::*;
        include!("runtime_tests/empty_terminal.rs");
    }

    mod run_slots {
        use super::*;
        include!("runtime_tests/run_slots.rs");
    }

    mod run_lifetime_model {
        use super::*;
        include!("runtime_tests/run_lifetime_model.rs");
    }

    mod repeated_timer_dst {
        use super::*;
        include!("runtime_tests/repeated_timer_dst.rs");
    }

    mod retry_dst {
        use super::*;
        include!("runtime_tests/retry_dst.rs");
    }

    mod retry_failure_model {
        use super::*;
        include!("runtime_tests/retry_failure_model.rs");
    }

    mod action_boundary_model {
        use super::*;
        include!("runtime_tests/action_boundary_model.rs");
    }

    include!("runtime_tests/recovery_verifier_contract_tests.rs");
    include!("runtime_tests/action_completion_before_frame_mutation.rs");
}
