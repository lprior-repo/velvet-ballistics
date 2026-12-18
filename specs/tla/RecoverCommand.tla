---- MODULE RecoverCommand ----
EXTENDS Naturals, Sequences, TLC

Scenarios == {"Success", "Duplicate", "CheckedOut", "Authority", "GateRetry", "SequenceRetry"}
VARIABLES scenario, stage, queued, owner, checkedOut, cursor, journal, quota, gate, full
vars == <<scenario, stage, queued, owner, checkedOut, cursor, journal, quota, gate, full>>

Init ==
    /\ scenario \in Scenarios /\ stage = 0 /\ queued = 0
    /\ owner = (scenario = "Duplicate") /\ checkedOut = (scenario = "CheckedOut")
    /\ gate = (scenario = "GateRetry") /\ full = (scenario = "SequenceRetry")
    /\ cursor = IF full THEN "None" ELSE IF owner THEN "Next+2" ELSE "Prior"
    /\ journal = IF owner THEN "StepStarted,ActionScheduledTicket" ELSE "Empty"
    /\ quota = IF owner THEN "Active" ELSE "Empty"

Record(action, result) ==
    PrintT("VBROW:" \o scenario \o "|" \o ToString(stage') \o "|" \o action \o "|" \o result
        \o "|" \o ToString(queued') \o "|" \o (IF owner' THEN "Recovered" ELSE "Empty")
        \o "|" \o (IF checkedOut' THEN "Y" ELSE "N") \o "|" \o cursor'
        \o "|" \o quota' \o "|" \o journal' \o "|" \o (IF gate' THEN "Y" ELSE "N")
        \o "|" \o (IF full' THEN "Y" ELSE "N"))

Enqueue ==
    /\ stage \in {0, 3} /\ queued = 0 /\ queued' = 1 /\ stage' = stage + 1
    /\ quota' = IF owner THEN "Active" ELSE "Queued"
    /\ UNCHANGED <<scenario, owner, checkedOut, cursor, journal, gate, full>>
    /\ Record(IF stage = 0 THEN "Enqueue" ELSE "EnqueueRetry", "Ok")

Decision == CASE owner \/ checkedOut -> "RunAlreadyExists"
              [] scenario = "Authority" -> "AuthorityMismatch"
              [] gate -> "GateConflict"
              [] full -> "SequenceFailure"
              [] OTHER -> "Recovered"
Dispatch ==
    /\ queued = 1 /\ queued' = 0 /\ stage' = stage + 1
    /\ UNCHANGED <<scenario, checkedOut, gate, full>>
    /\ IF Decision = "Recovered"
       THEN /\ owner' = TRUE /\ quota' = "Active"
            /\ cursor' = IF scenario = "GateRetry" THEN "Next" ELSE "Next+2"
            /\ journal' = IF scenario = "GateRetry" THEN "Empty" ELSE "StepStarted,ActionScheduledTicket"
       ELSE /\ UNCHANGED <<owner, cursor, journal>>
            /\ quota' = IF owner THEN "Active" ELSE "Empty"
    /\ Record("Dispatch", Decision)

Repair ==
    /\ stage = 2 /\ (gate \/ full) /\ stage' = 3
    /\ gate' = FALSE /\ full' = FALSE
    /\ UNCHANGED <<scenario, queued, owner, checkedOut, cursor, journal, quota>>
    /\ IF gate THEN Record("ReleaseGate", "Released") ELSE Record("DropSequence", "Freed")

Finished == IF scenario \in {"GateRetry", "SequenceRetry"} THEN stage = 5 ELSE stage = 2
Next == Enqueue \/ Dispatch \/ Repair \/ (Finished /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
TypeOK ==
    /\ scenario \in Scenarios /\ stage \in 0..5 /\ queued \in 0..1
    /\ owner \in BOOLEAN /\ checkedOut \in BOOLEAN /\ gate \in BOOLEAN /\ full \in BOOLEAN
    /\ cursor \in {"Prior", "None", "Next", "Next+2"}
    /\ journal \in {"Empty", "StepStarted,ActionScheduledTicket"}
    /\ quota \in {"Empty", "Queued", "Active"}
OwnershipSafety ==
    /\ (owner <=> quota = "Active") /\ ~(owner /\ checkedOut)
    /\ (owner <=> cursor \in {"Next", "Next+2"})
    /\ (cursor = "Next+2" <=> journal # "Empty")
    /\ (Finished => (owner <=> scenario \notin {"Authority", "CheckedOut"}))
QueueSafety == /\ (queued = 1 <=> stage \in {1, 4})
               /\ (quota = "Queued" <=> queued = 1 /\ ~owner)
SequencePreconditions ==
    /\ (full <=> scenario = "SequenceRetry" /\ stage <= 2)
    /\ (gate <=> scenario = "GateRetry" /\ stage <= 2)
    /\ (~owner => cursor = IF scenario = "SequenceRetry" THEN "None" ELSE "Prior")
FiniteProgress == <> Finished
====
