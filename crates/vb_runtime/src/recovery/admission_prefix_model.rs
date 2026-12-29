use super::recover_run_budget_origin;
use crate::admission::RunAdmission;
use crate::shard::lifecycle::owned_activation::validate_pristine_prefix_events;
use crate::shard::lifecycle::tests::journal_bytes_budget;
use vb_core::budget::AggregateResourceBudget;
use vb_core::ids::{RunId, StepIdx, TenantId, WorkflowDigest};
use vb_core::{CapabilitySet, RuntimePolicy};
use vb_storage::compat;
use vb_storage::{EventSeq, JournalEvent, RunInputBinding, RunPolicyPin};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(97_001);
const DIGEST: WorkflowDigest = WorkflowDigest::from_bytes([7; 32]);

fn admission_row(budget: Option<AggregateResourceBudget>) -> JournalEvent {
    let (run, seq) = (RUN, EventSeq::new(1));
    let (artifact_digest, input_digest) = (DIGEST, RunInputBinding::Digest(DIGEST));
    let (policy_pin, policy) = (RunPolicyPin::Pinned(DIGEST), RuntimePolicy::Strict);
    let granted_capabilities = CapabilitySet::empty();
    match budget {
        Some(budget) => JournalEvent::RunAdmissionBudget {
            run,
            seq,
            artifact_digest,
            input_digest,
            policy_pin,
            granted_capabilities,
            policy,
            budget,
        },
        None => JournalEvent::RunAdmission {
            run,
            seq,
            artifact_digest,
            input_digest,
            policy_pin,
            granted_capabilities,
            policy,
        },
    }
}

fn row(kind: char, position: u64) -> Check<JournalEvent> {
    let (run, seq) = (RUN, EventSeq::new(position));
    let held = compat::SchemaVersion::new(1, 0, 0);
    let compatibility = |seq| JournalEvent::CompatibilityDecisionEvent {
        run,
        seq,
        decision: compat::decide_boundary(
            compat::artifact_ir_version_inputs(held),
            compat::schema_version_digest(held),
            compat::schema_version_digest(compat::CURRENT_IR_VERSION),
        ),
    };
    let tenant = |run| JournalEvent::TenantAdmissionEvent {
        run,
        seq,
        tenant: TenantId::new(7),
        cost_units: 42,
    };
    Ok(match kind {
        'C' => compatibility(seq),
        'c' => compatibility(EventSeq::new(position + 1)),
        'T' => tenant(run),
        't' => tenant(RunId::new(97_002)),
        'O' => JournalEvent::RunBudgetOriginEvent {
            run,
            seq,
            started_millis: 1_000,
        },
        'S' => JournalEvent::StepStarted {
            run,
            seq,
            step: StepIdx::ZERO,
            attempt: 1,
        },
        _ => return Err(format!("unknown row {kind}").into()),
    })
}

#[test]
fn admission_prefix_readers_agree_with_tlc() -> Check {
    let mut wrong = Vec::new();
    let rows = include_str!("../../tests/fixtures/admission_prefix.txt");
    for line in rows.lines() {
        let mut fields = line.split('|');
        let budget = match fields.next() {
            Some("budget") => Some(journal_bytes_budget(1_000_000)),
            Some("plain") => None,
            _ => return Err(format!("malformed row {line}").into()),
        };
        let tail = fields.next().ok_or("tail missing")?;
        let expected = fields.next().ok_or("verdict missing")?;
        let mut events = vec![
            JournalEvent::RunAccepted {
                run: RUN,
                seq: EventSeq::ZERO,
                workflow: DIGEST,
            },
            admission_row(budget),
        ];
        for (kind, position) in tail.chars().zip(2..) {
            events.push(row(kind, position)?);
        }
        let caps = CapabilitySet::empty();
        let policy = RuntimePolicy::Strict;
        let admission = match budget {
            Some(budget) => RunAdmission::with_budget(DIGEST, RUN, caps, policy, budget),
            None => RunAdmission::new(DIGEST, RUN, caps, policy),
        };
        let activated = validate_pristine_prefix_events(RUN, &events).is_ok();
        let recovered = recover_run_budget_origin(&events, RUN, &admission).is_ok();
        let seen = format!("{}{}", u8::from(activated), u8::from(recovered));
        if seen != expected {
            wrong.push(format!("{line}: readers say {seen}"));
        }
    }
    check_assert_eq!(rows.lines().count(), 530);
    check_condition!(wrong.is_empty(), "{}", wrong.join("\n"));
    Ok(())
}
