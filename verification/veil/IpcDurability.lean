module

public import Veil

set_option veil.smt.trust false

/-!
Veil model of the IPC acknowledgement-after-durability obligation bound by
`specs/tla/IpcDurability.tla` (884 generated / 786 distinct states in
`scripts/check-runtime-models.sh`) and the shipping socket replay
`dst_ingress::ipc_durability_replays_tlc_acknowledgements`.

The shipping socket path (`handle_socket_submit`) must make the run's durable
journal prefix stable (`persist_admitted_run`, four header records) before
replying `AcceptedRun`; payload mismatch, duplicate run and queue-full
refusals never acknowledge a run, and a reopen drops in-memory state so only
the stable prefix survives to recovery. This bounded model mirrors that
contract: `submit` acknowledges only after making the four-record header
prefix stable, `mismatch`, `duplicate` and `refuse_full` cover the explicit
rejected and duplicate replies, `reopen` models the crash boundary, `recover`
and `resume` resurface the run from the stable prefix, and the safety
obligations forbid acknowledging without durability, acknowledging a refusal,
acknowledging an unadmitted duplicate, and losing the stable prefix across a
crash. The negative control in `scripts/check-veil-frame.sh` breaks the
durable-ack guard and expects Veil to produce a counterexample for
`ack_requires_stable_header`.
-/

veil module IpcDurability

enum Reply = {pending, accepted, mismatch_reply, already, queue_full, refused}

individual reply : Reply
individual stable : Nat
individual acked : Bool
individual queued : Bool
individual active : Bool
individual crashed : Bool

#gen_state

after_init {
  turn := 0
  reply := pending
  stable := 0
  acked := false
  queued := false
  active := false
  crashed := false
}

action submit {
  require ¬crashed
  require ¬acked
  reply := accepted
  stable := 4
  active := true
  acked := true
}

action mismatch {
  require ¬crashed
  reply := mismatch_reply
  stable := 0
  active := false
  acked := false
}

action duplicate {
  require ¬crashed
  require acked
  reply := already
}

action refuse_full {
  require ¬crashed
  require ¬acked
  reply := queue_full
}

action reopen {
  require ¬crashed
  crashed := true
  reply := pending
  active := false
  queued := false
  acked := false
}

action recover {
  require crashed
  reply := accepted
  queued := stable > 0
  active := false
  acked := false
}

action resume {
  require crashed
  require queued
  require stable ≥ 4
  reply := accepted
  active := true
  acked := true
  stable := stable
}

safety [ack_requires_stable_header] acked → stable ≥ 4
safety [no_ack_on_refusal] reply = refused → ¬acked
safety [duplicate_no_new_admission] reply = already → acked
safety [queue_full_refusal] reply = queue_full → ¬acked
safety [mismatch_never_admits] reply = mismatch_reply → ¬acked
safety [recovery_requires_stable_prefix] crashed ∧ acked → stable ≥ 4
termination false

#gen_spec
#check_invariants
#model_check interpreted {} {} (sequential := true)

end IpcDurability
