---- MODULE GateLifecycle ----
EXTENDS Naturals, Sequences, TLC

CONSTANT Cases

VARIABLES caseId, pc, phase, kind, delegated, bindingOk, decision, writes, now, lastResult, callbacks, limited, refuse
vars == <<caseId, pc, phase, kind, delegated, bindingOk, decision, writes, now, lastResult, callbacks, limited, refuse>>
DurabilityProfile == "Volatile"

Budget(open, op) == <<open, "LimitToFailure", op, op>>
Ops(c) == CASE c = "legacy_deny_budget" -> Budget("OpenLegacy", "Deny")
             [] c = "legacy_timeout_budget" -> Budget("OpenLegacy", "Timeout")
             [] c = "bound_deny_budget" -> Budget("OpenBound", "Deny")
             [] c = "bound_timeout_budget" -> Budget("OpenBound", "Timeout")
             [] c = "bound_approve_budget" -> <<"OpenBound", "LimitToFailure", "Approve", "Deny", "Deny">>
             [] c = "legacy_orphan" -> <<"OpenLegacy", "DetachRun", "Approve", "Approve">>
             [] c = "bound_orphan" -> <<"OpenBound", "DetachRun", "Approve", "Approve">>
             [] c = "legacy_duplicate" -> <<"OpenLegacy", "OpenLegacy", "OpenBound">>
             [] c = "bound_duplicate" -> <<"OpenBound", "OpenBound", "OpenLegacy">>
             [] c = "legacy_approve" -> <<"OpenLegacy", "Approve">>
             [] c = "legacy_deny" -> <<"OpenLegacy", "Deny">>
             [] c = "legacy_deny_atomic" -> <<"OpenLegacy", "DenyRefused", "Deny">>
             [] c = "legacy_more" -> <<"OpenLegacy", "MoreEvidence">>
             [] c = "legacy_delegate" -> <<"OpenLegacy", "Delegate", "WrongDelegate", "DelegateApprove">>
             [] c = "legacy_break" -> <<"OpenLegacy", "BreakGlass">>
             [] c = "legacy_timeout" -> <<"OpenLegacy", "TimeoutAtDeadline", "Timeout">>
             [] c = "legacy_timeout_atomic" -> <<"OpenLegacy", "TimeoutAtDeadline", "TimeoutRefused", "Timeout">>
             [] c = "legacy_bound_decision" -> <<"OpenLegacy", "BoundApprove">>
             [] c = "bound_approve" -> <<"OpenBound", "Approve">>
             [] c = "bound_deny" -> <<"OpenBound", "Deny">>
             [] c = "bound_deny_atomic" -> <<"OpenBound", "DenyRefused", "Deny">>
             [] c = "bound_more" -> <<"OpenBound", "MoreEvidence", "TimeoutAtDeadline", "Timeout">>
             [] c = "bound_delegate" -> <<"OpenBound", "Delegate", "WrongDelegate", "DelegateApprove">>
             [] c = "bound_break" -> <<"OpenBound", "BreakGlass">>
             [] c = "bound_stale" -> <<"OpenBound", "StaleBinding", "Approve">>
             [] c = "bound_legacy_decision" -> <<"OpenBound", "LegacyApprove">>
             [] c = "bound_timeout" -> <<"OpenBound", "TimeoutAtDeadline", "Timeout">>
             [] c = "bound_timeout_atomic" -> <<"OpenBound", "TimeoutAtDeadline", "TimeoutRefused", "Timeout">>
             [] c = "bound_expired_decision" -> <<"OpenBound", "ExpiredApprove">>
             [] c = "bound_exact_deadline" -> <<"OpenBound", "ExactApprove">>

Init == /\ caseId \in Cases
        /\ pc = 1
        /\ phase = "Running"
        /\ kind = "None"
        /\ delegated = FALSE
        /\ bindingOk = TRUE
        /\ decision = "None"
        /\ writes = ""
        /\ now = 500
        /\ lastResult = "Init"
        /\ callbacks = ""
        /\ limited = FALSE /\ refuse = FALSE

PlanLength == Len(Ops(caseId))
CurrentOp == Ops(caseId)[pc]
OpenLegacy == CurrentOp = "OpenLegacy"
OpenBound == CurrentOp = "OpenBound"
OpenGate == OpenLegacy \/ OpenBound
Bit(value) == IF value THEN "1" ELSE "0"
ClockAfter(op) == CASE op \in {"OpenLegacy", "OpenBound"} -> 500
                     [] op = "TimeoutAtDeadline" -> 1500
                     [] op = "Timeout" -> 1501
                     [] op = "TimeoutRefused" -> 1501
                     [] op = "ExpiredApprove" -> 1501
                     [] op = "ExactApprove" -> 1500
                     [] OTHER -> 600

Duplicate(op) == op \in {"OpenLegacy", "OpenBound"} /\ kind # "None"
Fallback(op) == limited /\ op \in {"Deny", "Timeout"}
OverBudget(op) == limited /\ kind = "Bound" /\ op = "Approve"
Detached(op) == phase = "Missing" /\ op = "Approve"
CallbackAfter(op) == CASE Duplicate(op) \/ OverBudget(op) \/ Detached(op) -> ""
                    [] Fallback(op) -> "F"
                    [] op = "OpenLegacy" -> "O"
                    [] op = "OpenBound" -> "B"
                    [] op \in {"Deny", "Timeout", "DenyRefused", "TimeoutRefused"} -> "P"
                    [] op \in {"Approve", "ExactApprove", "DelegateApprove"} ->
                         IF (kind = "Bound" /\ ~bindingOk) \/ (delegated /\ op # "DelegateApprove") THEN "" ELSE "D"
                    [] op \in {"MoreEvidence", "Delegate", "BreakGlass"} -> "D"
                    [] OTHER -> ""

ResultAfter(op) ==
  CASE Duplicate(op) -> "GateAlreadyOpen"
       [] Detached(op) -> IF kind = "None" THEN "GateNotOpen" ELSE "RunNotFound"
       [] OverBudget(op) -> "GateJournalBudgetExceeded"
       [] Fallback(op) -> IF refuse THEN "JournalFull" ELSE "GateJournalBudgetExceeded"
       [] op \in {"OpenLegacy", "OpenBound", "LimitToFailure", "DetachRun", "StaleBinding", "Approve", "ExactApprove", "DelegateApprove", "Deny", "MoreEvidence", "Delegate", "BreakGlass", "Timeout"} ->
         IF op = "Timeout" THEN "Ok"
         ELSE IF op \in {"Approve", "ExactApprove", "DelegateApprove"} /\ kind = "Bound" /\ ~bindingOk THEN "BoundGateBindingMismatch"
         ELSE IF op \in {"Approve", "ExactApprove"} /\ delegated THEN "GateWrongDelegate"
         ELSE "Ok"
       [] op = "BoundApprove" -> "LegacyGateWithoutBinding"
       [] op = "LegacyApprove" -> "BoundGateRequired"
       [] op = "WrongDelegate" -> "GateWrongDelegate"
       [] op = "ExpiredApprove" -> "DecisionAfterTimeout"
       [] op = "TimeoutAtDeadline" -> "NotTimedOut"
       [] op \in {"DenyRefused", "TimeoutRefused"} -> "JournalFull"

Advance ==
  /\ pc <= PlanLength
  /\ limited' = (limited \/ CurrentOp = "LimitToFailure")
  /\ refuse' = (CurrentOp = "LimitToFailure" \/ (refuse /\ ~Fallback(CurrentOp)))
  /\ IF Duplicate(CurrentOp) \/ OverBudget(CurrentOp) \/ (Fallback(CurrentOp) /\ refuse)
        THEN /\ UNCHANGED <<phase, kind, delegated, bindingOk, writes>>
             /\ decision' = "Refused"
        ELSE IF Detached(CurrentOp)
        THEN /\ UNCHANGED <<phase, delegated, bindingOk, writes>>
             /\ decision' = "Retired"
             /\ kind' = "None"
        ELSE IF Fallback(CurrentOp)
        THEN /\ phase' = "Failed"
             /\ kind' = "None"
             /\ delegated' = FALSE
             /\ bindingOk' = bindingOk
             /\ decision' = "BudgetExceeded"
             /\ writes' = writes \o "F"
        ELSE IF OpenGate
        THEN /\ phase' = "Resumable"
             /\ kind' = IF OpenLegacy THEN "Legacy" ELSE "Bound"
             /\ delegated' = FALSE
             /\ bindingOk' = TRUE
             /\ decision' = "None"
             /\ writes' = writes \o (IF OpenLegacy THEN "O" ELSE "B")
        ELSE CASE CurrentOp = "LimitToFailure" ->
                 /\ UNCHANGED <<phase, kind, delegated, bindingOk, decision, writes>>
               [] CurrentOp = "DetachRun" ->
                 /\ phase' = "Missing"
                 /\ UNCHANGED <<kind, delegated, bindingOk, decision, writes>>
               [] CurrentOp = "StaleBinding" ->
                 /\ phase' = phase
                 /\ kind' = kind
                 /\ delegated' = delegated
                 /\ bindingOk' = FALSE
                 /\ decision' = decision
                 /\ writes' = writes
               [] CurrentOp = "TimeoutAtDeadline" ->
                 /\ phase' = phase
                 /\ kind' = kind
                 /\ delegated' = delegated
                 /\ bindingOk' = bindingOk
                 /\ decision' = "Refused"
                 /\ writes' = writes
               [] CurrentOp = "Timeout" ->
                 /\ phase' = "Failed"
                 /\ kind' = "None"
                 /\ delegated' = FALSE
                 /\ bindingOk' = bindingOk
                 /\ decision' = "Escalated"
                 /\ writes' = writes \o "DF"
               [] CurrentOp \in {"WrongDelegate", "BoundApprove", "LegacyApprove", "ExpiredApprove"} ->
                 /\ phase' = phase
                 /\ kind' = kind
                 /\ delegated' = delegated
                 /\ bindingOk' = bindingOk
                 /\ decision' = "Refused"
                 /\ writes' = writes
               [] CurrentOp \in {"DenyRefused", "TimeoutRefused"} ->
                 /\ phase' = phase
                 /\ kind' = kind
                 /\ delegated' = delegated
                 /\ bindingOk' = bindingOk
                 /\ decision' = "Refused"
                 /\ writes' = writes
               [] CurrentOp \in {"Approve", "ExactApprove", "DelegateApprove"} ->
                 /\ IF (kind = "Bound" /\ ~bindingOk)
                       \/ (delegated /\ CurrentOp # "DelegateApprove")
                      THEN /\ phase' = phase
                           /\ kind' = kind
                           /\ delegated' = delegated
                           /\ bindingOk' = bindingOk
                           /\ decision' = "Refused"
                           /\ writes' = writes
                      ELSE /\ phase' = "Running"
                           /\ kind' = "None"
                           /\ delegated' = FALSE
                           /\ bindingOk' = bindingOk
                           /\ decision' = "Approved"
                           /\ writes' = writes \o "DR"
               [] CurrentOp = "Deny" ->
                 /\ phase' = "Failed"
                 /\ kind' = "None"
                 /\ delegated' = FALSE
                 /\ bindingOk' = bindingOk
                 /\ decision' = "Denied"
                 /\ writes' = writes \o "DF"
               [] CurrentOp = "MoreEvidence" ->
                 /\ phase' = "Resumable"
                 /\ kind' = kind
                 /\ delegated' = delegated
                 /\ bindingOk' = bindingOk
                 /\ decision' = "MoreEvidence"
                 /\ writes' = writes \o "D"
               [] CurrentOp = "Delegate" ->
                 /\ phase' = "Resumable"
                 /\ kind' = kind
                 /\ delegated' = TRUE
                 /\ bindingOk' = bindingOk
                 /\ decision' = "Delegated"
                 /\ writes' = writes \o "D"
               [] CurrentOp = "BreakGlass" ->
                 /\ phase' = "Running"
                 /\ kind' = "None"
                 /\ delegated' = FALSE
                 /\ bindingOk' = bindingOk
                 /\ decision' = "BreakGlassApproved"
                 /\ writes' = writes \o "DR"
  /\ now' = ClockAfter(CurrentOp)
  /\ lastResult' = ResultAfter(CurrentOp)
  /\ callbacks' = callbacks \o CallbackAfter(CurrentOp)
  /\ pc' = pc + 1
  /\ UNCHANGED caseId
  /\ PrintT("VBROW:" \o caseId \o "|" \o ToString(pc) \o "|" \o CurrentOp \o "|" \o phase \o "|" \o kind \o "|" \o Bit(delegated) \o "|" \o Bit(bindingOk) \o "|" \o decision \o "|" \o writes \o "|" \o ToString(now) \o "|" \o lastResult \o "|" \o DurabilityProfile \o "|" \o callbacks \o "|" \o phase' \o "|" \o kind' \o "|" \o Bit(delegated') \o "|" \o Bit(bindingOk') \o "|" \o decision' \o "|" \o writes' \o "|" \o ToString(now') \o "|" \o lastResult' \o "|" \o callbacks' \o "|" \o Bit(limited) \o "|" \o Bit(refuse) \o "|" \o Bit(limited') \o "|" \o Bit(refuse'))

Next == Advance \/ (pc > PlanLength /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Advance)

TypeOK == /\ caseId \in Cases
          /\ pc \in 1..(PlanLength + 1)
          /\ phase \in {"Running", "Resumable", "Failed", "Missing"}
          /\ limited \in BOOLEAN /\ refuse \in BOOLEAN
          /\ kind \in {"None", "Legacy", "Bound"}
          /\ delegated \in BOOLEAN
          /\ bindingOk \in BOOLEAN
          /\ decision \in {"None", "Refused", "Approved", "Denied", "MoreEvidence", "Delegated", "BreakGlassApproved", "Escalated", "BudgetExceeded", "Retired"}
          /\ Len(writes) <= 2 * PlanLength
          /\ now \in 500..1501
          /\ lastResult \in {"Init", "Ok", "NotTimedOut", "GateWrongDelegate", "LegacyGateWithoutBinding", "BoundGateRequired", "GateNotOpen", "DecisionAfterTimeout", "BoundGateBindingMismatch", "JournalFull", "GateJournalBudgetExceeded", "GateAlreadyOpen", "RunNotFound"}
          /\ callbacks \in STRING
          /\ Len(callbacks) <= PlanLength

PhaseCoherent == phase = "Missing" \/ (phase = "Running" /\ kind = "None")
                 \/ (phase = "Resumable" /\ kind \in {"Legacy", "Bound"})
                 \/ (phase = "Failed" /\ kind = "None")
GateSafety == /\ (refuse => limited /\ phase = "Resumable")
              /\ (decision = "Retired" => phase = "Missing" /\ kind = "None" /\ lastResult \in {"RunNotFound", "GateNotOpen"})
              /\ (decision = "Refused" => phase = "Resumable")
              /\ (decision \in {"MoreEvidence", "Delegated"} => phase = "Resumable")
              /\ (delegated => phase = "Resumable")
              /\ (decision \in {"Approved", "BreakGlassApproved"} => phase = "Running")
              /\ (decision \in {"Denied", "Escalated"} => phase = "Failed")
              /\ (decision = "BudgetExceeded" =>
                    /\ lastResult = "GateJournalBudgetExceeded"
                    /\ phase = "Failed" /\ writes \in {"OF", "BF"}
                    /\ callbacks \in {"OFF", "BFF"})
LastWrite == SubSeq(writes, Len(writes), Len(writes))
\* A failed run has RunFailed as its last row; a resumed one has RunResumed.
EndingIsJournaled == /\ (phase = "Failed" => LastWrite = "F")
                     /\ (decision \in {"Approved", "BreakGlassApproved"} => LastWrite = "R")
\* Only a decision bound to the gate as it stands now approves it.
ApprovalMatchesTheGate == decision = "Approved" => bindingOk
\* After the deadline the timeout is the only thing that still succeeds.
LateDecisionRefused == now > 1500 /\ lastResult = "Ok" => decision = "Escalated"
FiniteProgress == <> (pc = PlanLength + 1)
====
