#![forbid(unsafe_code)]

use vb_core::action::{ActionTicket, compute_action_idempotency_key};
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_core::policy::{
    DecisionCode, DecisionRecord, InfluenceState, PinnedAdmissionPolicy, PolicyDigest, PolicyLayer,
};
use vb_core::value::Taint;

pub(crate) fn make_ticket(run: u64, step: u16, seq: u64, action: u16) -> ActionTicket {
    let run_id = RunId::new(run);
    let step_id = StepIdx::new(step);
    let seq_id = SeqNo::new(seq);
    let action_id = ActionId::new(action);
    let key = compute_action_idempotency_key(run_id, 2, seq_id, action_id);
    ActionTicket {
        run: run_id,
        step: step_id,
        seq: seq_id,
        action: action_id,
        run_attempt: 2,
        attempt: 3,
        idempotency_key: key,
        capacity: 10,
        fencing_token: 0,
    }
}

pub(crate) fn make_digest(seed: u8) -> PolicyDigest {
    PolicyDigest::from_bytes([seed; 32])
}

pub(crate) fn make_decision(run: u64, outcome: DecisionCode, layer: PolicyLayer) -> DecisionRecord {
    DecisionRecord {
        ticket: make_ticket(run, 2, 7, 5),
        admission: PinnedAdmissionPolicy::Artifact(make_digest(1)),
        current_live: vb_core::policy::CurrentPolicyIdentity::Configured {
            digest: make_digest(2),
        },
        input_digest: make_digest(3),
        taint: Taint::Secret,
        outcome,
        layer,
        emergency_influence: InfluenceState::Active,
        compat_influence: InfluenceState::NotEvaluated,
    }
}
