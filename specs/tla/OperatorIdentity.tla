---- MODULE OperatorIdentity ----
EXTENDS Naturals, Sequences, TLC

\* A scheduled action is failed, then a StepStarted and a schedule are
\* presented to the summary tracker. The scalar checkpoint path is separate.
VARIABLES phase, fault, decision
vars == <<phase, fault, decision>>
Faults == {"valid", "already-completed", "input", "output", "abi", "run",
           "start-step", "start-epoch", "skipped-epoch", "same-epoch",
           "spent", "capacity", "row-gap", "repeat-sequence"}
Init == phase = "issued" /\ fault \in Faults /\ decision = "pending"
Prior == [epoch |-> 1, attempt |-> 1, capacity |-> 2, sequence |-> 2]
ProposedEpoch == CASE fault = "same-epoch" -> 1 [] fault = "skipped-epoch" -> 3 [] OTHER -> 2
Start == [epoch |-> IF fault = "start-epoch" THEN 1 ELSE ProposedEpoch,
          sameStep |-> fault # "start-step", row |-> 10]
Schedule == [epoch |-> ProposedEpoch, attempt |-> IF fault = "spent" THEN 2 ELSE 1,
             capacity |-> IF fault = "capacity" THEN 3 ELSE 2,
             row |-> IF fault = "row-gap" THEN 12 ELSE 11,
             sequence |-> IF fault = "repeat-sequence" THEN Prior.sequence ELSE Prior.sequence + 3]
Identity == /\ fault # "input" /\ fault # "output" /\ fault # "abi"
            /\ Schedule.capacity = Prior.capacity
Reset == /\ phase = "failed" /\ Identity /\ Start.sameStep
         /\ Schedule.epoch = Start.epoch /\ Schedule.epoch = Prior.epoch + 1
         /\ Schedule.row = Start.row + 1 /\ Schedule.sequence > Prior.sequence
         /\ Schedule.attempt = 1
Resolve == /\ phase = "issued" /\ phase' = IF fault = "already-completed" THEN "done" ELSE "failed"
           /\ UNCHANGED <<fault, decision>>
Offer == /\ phase \in {"failed", "done"} /\ phase' = "checked" /\ UNCHANGED fault
         /\ decision' = IF fault = "run" THEN "wrong-run" ELSE IF Reset THEN "accepted" ELSE "blocked"
         /\ PrintT("VBROW:" \o fault \o "|" \o decision')
Next == Resolve \/ Offer \/ (phase = "checked" /\ UNCHANGED vars)
OnlyFailedIdentity == phase = "checked" =>
    decision = CASE fault = "valid" -> "accepted" [] fault = "run" -> "wrong-run" [] OTHER -> "blocked"
====
