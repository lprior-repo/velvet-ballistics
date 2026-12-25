---- MODULE ResumeBoundary ----
EXTENDS Naturals, Sequences, TLC

CONSTANT Cases
States == {"Missing", "Running", "Resumable", "Resuming"}
Results == {"Resumed", "AlreadyRunning", "AlreadySuspended", "AppendFailed", "DriveFailed", "NotFound", "NotResumable", "GateOpen"}
JournalKinds == {"Resumed", "StepStarted", "WaitScheduled"}
RuntimeEvents == {"Resume", "ResumeRollback", "AwaitTimer"}

Original == [step |-> 1, generation |-> 1, deadline |-> 10]
Renewed == [step |-> 1, generation |-> 2, deadline |-> 14]
NoTimer == [step |-> 0, generation |-> 0, deadline |-> 0]
TimerCode(t) == IF t = NoTimer THEN "-"
                ELSE "Wait:" \o ToString(t.step) \o ":" \o ToString(t.generation) \o ":" \o ToString(t.deadline)
VARIABLES caseId, state, pendingAction, pendingTimer, attempted, accepted, stateEvents, result
vars == <<caseId, state, pendingAction, pendingTimer, attempted, accepted, stateEvents, result>>

\* A live-wait run keeps its timer. An unarmed run has no boundary and is driven.
Init ==
    /\ caseId \in Cases
    /\ state = CASE caseId = "already-running" -> "Running"
                    [] caseId = "missing" -> "Missing"
                    [] caseId = "not-resumable" -> "Resuming"
                    [] caseId = "gate-open" -> "Resumable"
                    [] OTHER -> "Resumable"
    /\ pendingAction = FALSE
    /\ pendingTimer = IF caseId = "live-wait" THEN Original ELSE NoTimer
    /\ attempted = <<>>
    /\ accepted = <<>>
    /\ stateEvents = <<>>
    /\ result = "None"

RECURSIVE Join(_)
Join(xs) == IF xs = <<>> THEN "-" ELSE
    IF Len(xs) = 1 THEN xs[1] ELSE xs[1] \o "," \o Join(SubSeq(xs, 2, Len(xs)))
Bit(value) == IF value THEN "1" ELSE "0"
Emit == PrintT("VBROW:" \o caseId \o "|" \o result' \o "|" \o state'
    \o "|" \o Join(attempted') \o "|" \o Join(accepted')
    \o "|" \o Join(stateEvents') \o "|" \o Bit(pendingAction')
    \o "|" \o TimerCode(pendingTimer) \o "|" \o TimerCode(pendingTimer'))

ResumeLiveWait ==
    /\ caseId = "live-wait" /\ state = "Resumable" /\ state' = "Resumable"
    /\ attempted' = <<>> /\ accepted' = <<>> /\ stateEvents' = <<>>
    /\ result' = "AlreadySuspended"
    /\ UNCHANGED <<caseId, pendingAction, pendingTimer>> /\ Emit
ResumeUnarmedSuccess ==
    /\ caseId = "unarmed" /\ state = "Resumable" /\ state' = "Resumable"
    /\ attempted' = <<"Resumed", "StepStarted", "WaitScheduled">>
    /\ accepted' = <<"Resumed", "StepStarted", "WaitScheduled">>
    /\ stateEvents' = <<"Resume", "AwaitTimer">>
    /\ pendingTimer' = Renewed
    /\ result' = "Resumed"
    /\ UNCHANGED <<caseId, pendingAction>> /\ Emit
ResumeAppendRefusal ==
    /\ caseId = "unarmed-append-refusal" /\ state = "Resumable" /\ state' = "Resumable"
    /\ attempted' = <<"Resumed">> /\ accepted' = <<>>
    /\ stateEvents' = <<"Resume", "ResumeRollback">> /\ result' = "AppendFailed"
    /\ UNCHANGED <<caseId, pendingAction, pendingTimer>> /\ Emit
ResumeDriveRefusal ==
    /\ caseId = "unarmed-drive-refusal" /\ state = "Resumable" /\ state' = "Resumable"
    /\ attempted' = <<"Resumed", "StepStarted", "WaitScheduled">> /\ accepted' = <<"Resumed">>
    /\ stateEvents' = <<"Resume", "ResumeRollback", "ResumeRollback">> /\ result' = "DriveFailed"
    /\ UNCHANGED <<caseId, pendingAction, pendingTimer>> /\ Emit
ResumeAlreadyRunning ==
    /\ caseId = "already-running" /\ state = "Running" /\ state' = "Running"
    /\ attempted' = <<>> /\ accepted' = <<>> /\ stateEvents' = <<>>
    /\ result' = "AlreadyRunning"
    /\ UNCHANGED <<caseId, pendingAction, pendingTimer>> /\ Emit
ResumeMissing ==
    /\ caseId = "missing" /\ state = "Missing" /\ state' = "Missing"
    /\ attempted' = <<>> /\ accepted' = <<>> /\ stateEvents' = <<>>
    /\ result' = "NotFound"
    /\ UNCHANGED <<caseId, pendingAction, pendingTimer>> /\ Emit
ResumeNotResumable ==
    /\ caseId = "not-resumable" /\ state = "Resuming" /\ state' = "Resuming"
    /\ attempted' = <<>> /\ accepted' = <<>> /\ stateEvents' = <<>>
    /\ result' = "NotResumable"
    /\ UNCHANGED <<caseId, pendingAction, pendingTimer>> /\ Emit
ResumeGateOpen ==
    /\ caseId = "gate-open" /\ state = "Resumable" /\ state' = "Resumable"
    /\ attempted' = <<>> /\ accepted' = <<>> /\ stateEvents' = <<>>
    /\ result' = "GateOpen"
    /\ UNCHANGED <<caseId, pendingAction, pendingTimer>> /\ Emit

Next == \/ result = "None" /\ (ResumeLiveWait \/ ResumeUnarmedSuccess \/ ResumeAppendRefusal
             \/ ResumeDriveRefusal \/ ResumeAlreadyRunning \/ ResumeMissing
             \/ ResumeNotResumable \/ ResumeGateOpen)
        \/ result # "None" /\ UNCHANGED vars
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Progress == <> (result # "None")
ResumeEventuallyResponds == Progress
TypeOK ==
    /\ caseId \in Cases /\ state \in States
    /\ pendingAction \in BOOLEAN /\ pendingTimer \in {Original, Renewed, NoTimer}
    /\ (pendingTimer = Renewed <=> result = "Resumed")
    /\ attempted \in Seq(JournalKinds) /\ accepted \in Seq(JournalKinds)
    /\ stateEvents \in Seq(RuntimeEvents) /\ result \in {"None"} \cup Results
AcceptedWasAttempted == accepted = SubSeq(attempted, 1, Len(accepted))
ResumeGuardsPreserveState ==
    /\ (result = "AlreadyRunning" => state = "Running")
    /\ (result = "AlreadySuspended" => state = "Resumable")
    /\ (result = "NotFound" => state = "Missing")
    /\ (result = "NotResumable" => state = "Resuming")
    /\ (result = "GateOpen" => state = "Resumable")
\* A live suspension is never re-driven: a resume that reports it writes nothing.
LiveSuspensionWritesNothing ==
    result = "AlreadySuspended" => attempted = <<>> /\ accepted = <<>> /\ pendingTimer = Original
AppendRefusalRollsBackToResumable == result = "AppendFailed" => state = "Resumable"
DriveFailureRollsBackToResumable == result = "DriveFailed" => state = "Resumable"
RefusalPreservesAcceptedWrites == result = "AppendFailed" => accepted = <<>>
DriveFailureKeepsResumedWrite == result = "DriveFailed" => accepted = <<"Resumed">>
SuccessfulResumeWritesInOrder == result = "Resumed" => accepted = <<"Resumed", "StepStarted", "WaitScheduled">>
StateEventsMatchOutcome ==
    /\ (result = "Resumed" => stateEvents = <<"Resume", "AwaitTimer">>)
    /\ (result = "AppendFailed" => stateEvents = <<"Resume", "ResumeRollback">>)
    /\ (result = "DriveFailed" => stateEvents = <<"Resume", "ResumeRollback", "ResumeRollback">>)
    /\ (result \in {"AlreadyRunning", "AlreadySuspended", "NotFound", "NotResumable", "GateOpen"} => stateEvents = <<>>)
THEOREM Spec => []TypeOK
====
