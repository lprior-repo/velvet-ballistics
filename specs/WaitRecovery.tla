---- MODULE WaitRecovery ----
EXTENDS Naturals, Sequences

\* COMPLEMENT to specs/StrictTimerRecovery.tla (read that first). Same
\* workflow as repeated_timer_dst.rs / strict_timer_dst.rs:
\*   step0 SetConst -> step1 WaitUntil -> step2 WaitUntil -> step3 Finish.
\* StrictTimerRecovery models rows at journal granularity with <= 2 restarts,
\* ONE refusal and no delivery queue. This module adds what it excludes:
\*   * the FIFO of queued deliveries (bound 2), so a duplicate or stale queued
\*     delivery is rejected at DISPATCH (Tick), not only at enqueue;
\*   * up to 3 Reopen, up to 2 refusals, the refusal being of EITHER the
\*     second-schedule batch (ArmRefusal) or the finish batch (ArmFinishRefusal);
\*   * a Submit action (admission itself is not a boundary row).
\* It deliberately has COARSER rows: only the five boundary rows below.
\*
\* Mapping onto StrictTimerRecovery on the shared subset (its journal length
\* -> this module's durable phase / live frame (pc, charged)):
\*   9  (..Schedule1)          -> W1   (1,2) token=first
\*   10 (..Resolved1)          -> R1   (2,2) no token   [Strict "paused"]
\*   12 (..Start2,Schedule2)   -> W2   (2,3) token=second
\*   13 (..Resolved2)          -> R2   (3,3) no token   [Strict "paused"]
\*   16 (..Finished)           -> Done (3,4) done
\* Strict's `charged` = number of Start* rows = `executed` here; Strict's
\* Cold(h) is this module's Rec(journal). Restriction of this module to
\* restarts <= 2, one refusal, no queue duplicates reaches only states that
\* project into Strict's 33-state graph (not mechanically checked; the Rust
\* replay of both fixtures is the only executable link).
\*
\* ASSUMPTIONS: (A1) each batch is atomic and durable or absent (no torn
\* writes); R2 and Finished are NOT atomic together here (finish is a separate
\* batch, as in Strict). (A2) single writer. (A3) an idle Tick re-drives a run
\* whose follow-up batch was refused (the Rust tests only show the retry after
\* Reopen). (A4) a refusal affects only the NEXT drive append of the armed
\* kind and is lost on Reopen. (A5) Finish charges one step (executed 4),
\* matching Strict's Cold. (A6) no early fires, cancellation, clocks, migration.
\* The delivery token of a wait is its schedule's generation, re-derived by
\* recovery, so a token captured before Reopen stays valid while its wait is
\* pending: "first" and "second" are stable names.

CONSTANTS MaxReopen, MaxArm, QueueBound

VARIABLES journal, pc, executed, pending, queue, armed, submitted,
          nReopen, nArm, act, out
vars == <<journal, pc, executed, pending, queue, armed, submitted,
          nReopen, nArm, act, out>>

History == <<"S1", "R1", "S2", "R2", "F">>

Phase(j) == CASE Len(j) = 0 -> "New" [] Len(j) = 1 -> "W1" [] Len(j) = 2 -> "R1"
              [] Len(j) = 3 -> "W2" [] Len(j) = 4 -> "R2" [] OTHER -> "Done"

\* Recovery from durable rows alone (the refinement mapping).
Charge(r) == CASE r = "S1" -> 2 [] r = "S2" -> 1 [] r = "F" -> 1 [] OTHER -> 0
RECURSIVE Sum(_)
Sum(j) == IF j = <<>> THEN 0 ELSE Charge(Head(j)) + Sum(Tail(j))
Last(j) == j[Len(j)]
RecPending(j) == IF j = <<>> THEN "none"
                 ELSE IF Last(j) = "S1" THEN "first"
                 ELSE IF Last(j) = "S2" THEN "second" ELSE "none"
RecPc(j) == IF j = <<>> THEN 0
            ELSE CASE Last(j) = "S1" -> 1 [] Last(j) = "R1" -> 2 [] Last(j) = "S2" -> 2
                   [] OTHER -> 3
Tok(letter) == IF letter = "F" THEN "first" ELSE "second"

Init ==
    /\ journal = <<>> /\ pc = 0 /\ executed = 0 /\ pending = "none"
    /\ queue = <<>> /\ armed = "none" /\ submitted = FALSE
    /\ nReopen = 0 /\ nArm = 0 /\ act = "Init" /\ out = "None"

Submit ==
    /\ ~submitted /\ submitted' = TRUE
    /\ act' = "Submit" /\ out' = "Accepted"
    /\ UNCHANGED <<journal, pc, executed, pending, queue, armed, nReopen, nArm>>

Arm(kind, a) ==
    /\ armed = "none" /\ nArm < MaxArm
    /\ armed' = kind /\ nArm' = nArm + 1
    /\ act' = a /\ out' = "Accepted"
    /\ UNCHANGED <<journal, pc, executed, pending, queue, submitted, nReopen>>
ArmRefusal == Arm("sched", "ArmRefusal")
ArmFinishRefusal == Arm("finish", "ArmFinishRefusal")

\* Enqueue check: a token that is not the pending generation is rejected.
Fire(t, letter, a) ==
    /\ Len(queue) < QueueBound
    /\ act' = a
    /\ IF pending = t
       THEN out' = "Accepted" /\ queue' = Append(queue, letter)
       ELSE out' = "InvalidTimerFire" /\ UNCHANGED queue
    /\ UNCHANGED <<journal, pc, executed, pending, armed, submitted, nReopen, nArm>>
FireFirst == Fire("first", "F", "FireFirst")
FireSecond == Fire("second", "S", "FireSecond")

\* One tick: dispatch the head delivery (rechecking authority) or, with an
\* empty queue, drive the run (first schedule, retry refused batch, or idle).
Stale ==
    /\ out' = "InvalidTimerFire" /\ queue' = Tail(queue)
    /\ UNCHANGED <<journal, pc, executed, pending, armed>>

\* Resolution durable, then try the follow-up batch.
FollowSchedule ==
    /\ IF armed = "sched"
       THEN /\ out' = "Refused" /\ armed' = "none"
            /\ journal' = journal \o <<"R1">>
            /\ pc' = 2 /\ executed' = executed /\ pending' = "none"
       ELSE /\ out' = "Accepted" /\ UNCHANGED armed
            /\ journal' = journal \o <<"R1", "S2">>
            /\ pc' = 2 /\ executed' = executed + 1 /\ pending' = "second"
FollowFinish ==
    /\ IF armed = "finish"
       THEN /\ out' = "Refused" /\ armed' = "none"
            /\ journal' = journal \o <<"R2">>
            /\ pc' = 3 /\ executed' = executed /\ pending' = "none"
       ELSE /\ out' = "Accepted" /\ UNCHANGED armed
            /\ journal' = journal \o <<"R2", "F">>
            /\ pc' = 3 /\ executed' = executed + 1 /\ pending' = "none"

Dispatch ==
    IF Tok(Head(queue)) # pending THEN Stale
    ELSE /\ queue' = Tail(queue)
         /\ IF pending = "first" THEN FollowSchedule ELSE FollowFinish

Drive ==
    /\ UNCHANGED queue
    /\ CASE Len(journal) = 0 ->
            /\ journal' = <<"S1">> /\ pc' = 1 /\ executed' = 2
            /\ pending' = "first" /\ out' = "Accepted" /\ UNCHANGED armed
         [] Len(journal) = 2 ->
            IF armed = "sched"
            THEN /\ out' = "Refused" /\ armed' = "none"
                 /\ UNCHANGED <<journal, pc, executed, pending>>
            ELSE /\ journal' = journal \o <<"S2">> /\ pc' = 2
                 /\ executed' = executed + 1 /\ pending' = "second"
                 /\ out' = "Accepted" /\ UNCHANGED armed
         [] Len(journal) = 4 ->
            IF armed = "finish"
            THEN /\ out' = "Refused" /\ armed' = "none"
                 /\ UNCHANGED <<journal, pc, executed, pending>>
            ELSE /\ journal' = journal \o <<"F">> /\ pc' = 3
                 /\ executed' = executed + 1 /\ pending' = "none"
                 /\ out' = "Accepted" /\ UNCHANGED armed
         [] OTHER -> /\ out' = "Accepted"
                     /\ UNCHANGED <<journal, pc, executed, pending, armed>>

Tick ==
    /\ submitted /\ act' = "Tick"
    /\ IF queue # <<>> THEN Dispatch ELSE Drive
    /\ UNCHANGED <<submitted, nReopen, nArm>>

\* Volatile state (pc, executed, pending, queue, armed) is lost and rebuilt.
Reopen ==
    /\ nReopen < MaxReopen /\ nReopen' = nReopen + 1
    /\ pc' = RecPc(journal) /\ executed' = Sum(journal) /\ pending' = RecPending(journal)
    /\ queue' = <<>> /\ armed' = "none"
    /\ act' = "Reopen" /\ out' = "Accepted"
    /\ UNCHANGED <<journal, submitted, nArm>>

Next == Submit \/ Tick \/ FireFirst \/ FireSecond \/ ArmRefusal \/ ArmFinishRefusal \/ Reopen
FireCurrent == (pending = "first" /\ FireFirst) \/ (pending = "second" /\ FireSecond)

\* FAIRNESS (liveness only): weak fairness on Submit, Tick, and on firing the
\* currently pending token. Faults (ArmRefusal, ArmFinishRefusal, Reopen) are
\* finite by counters. Stale fires and duplicate fires are NOT fair and may
\* repeat. A refusal is consumed by the drive it hits, so Tick retries succeed.
Spec == Init /\ [][Next]_vars /\ WF_vars(Submit) /\ WF_vars(Tick) /\ WF_vars(FireCurrent)

StateConstraint == nReopen <= MaxReopen /\ nArm <= MaxArm /\ Len(queue) <= QueueBound

TypeOK ==
    /\ journal \in {SubSeq(History, 1, n) : n \in 0..5}
    /\ pc \in 0..3 /\ executed \in 0..4
    /\ pending \in {"none", "first", "second"}
    /\ queue \in Seq({"F", "S"}) /\ Len(queue) <= QueueBound
    /\ armed \in {"none", "sched", "finish"}
    /\ submitted \in BOOLEAN /\ nReopen \in 0..MaxReopen /\ nArm \in 0..MaxArm
    /\ act \in {"Init", "Submit", "Tick", "FireFirst", "FireSecond", "ArmRefusal",
                "ArmFinishRefusal", "Reopen"}
    /\ out \in {"None", "Accepted", "InvalidTimerFire", "Refused"}

\* Journal is always a prefix of the full history.
JournalPrefix == journal = SubSeq(History, 1, Len(journal))
\* At most one resolution per wait, and none without its schedule.
AtMostOneResolution ==
    \A r \in {"R1", "R2"} : Len(SelectSeq(journal, LAMBDA x : x = r)) <= 1
NoResolutionWithoutSchedule ==
    /\ (\E i \in DOMAIN journal : journal[i] = "R1") => (\E i \in DOMAIN journal : journal[i] = "S1")
    /\ (\E i \in DOMAIN journal : journal[i] = "R2") => (\E i \in DOMAIN journal : journal[i] = "S2")
\* Recovery refinement mapping: the volatile frame always equals Rec(journal);
\* in particular immediately after Reopen.
VolatileIsRecOfDurable ==
    /\ pc = RecPc(journal) /\ executed = Sum(journal) /\ pending = RecPending(journal)
\* executed <= rows with durable evidence + 1 (SetConst leaves no row).
ExecutedBound == executed <= Len(journal) + 1

JournalGrows ==
    [][Len(journal) <= Len(journal') /\ SubSeq(journal', 1, Len(journal)) = journal]_vars
StaleNeverChangesJournal ==
    [][out' = "InvalidTimerFire" => UNCHANGED <<journal, pc, executed, pending>>]_vars
RefusalLeavesOnlyResolution ==
    [][out' = "Refused" => (journal' = journal \/ Last(journal') \in {"R1", "R2"})]_vars
DispatchAuthority ==
    [][(act' = "Tick" /\ queue # <<>>) =>
        (queue' = Tail(queue) /\ ((out' = "InvalidTimerFire") <=> (Tok(Head(queue)) # pending)))]_vars
EnqueueAuthority ==
    [][act' \in {"FireFirst", "FireSecond"} =>
        ((out' = "Accepted") <=> pending = (IF act' = "FireFirst" THEN "first" ELSE "second"))]_vars
ReopenRebuilds ==
    [][act' = "Reopen" => (UNCHANGED journal /\ queue' = <<>> /\ armed' = "none")]_vars

Termination == <>(Len(journal) = 5)
====
