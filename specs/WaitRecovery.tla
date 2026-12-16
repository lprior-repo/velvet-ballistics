---- MODULE WaitRecovery ----
EXTENDS Naturals, Sequences

\* COMPLEMENT to specs/StrictTimerRecovery.tla (read that first). Same
\* workflow as repeated_timer_dst.rs / strict_timer_dst.rs:
\*   step0 SetConst -> step1 WaitUntil -> step2 WaitUntil -> step3 Finish.
\* StrictTimerRecovery models rows at journal granularity with <= 2 restarts,
\* ONE refusal and no delivery queue. This module adds what it excludes:
\*   * one FIFO (bound 2) shared by Submit and the two timer deliveries; the
\*     FIFO bound is checked at enqueue (QueueFull), authority is decided at
\*     DISPATCH (Tick): a stale token is InvalidTimerFire, a second Submit is
\*     Rejected (RunAlreadyExists while active, header DuplicateEvent when done);
\*   * up to 3 optional Reopen, up to 2 arms, each refusing the NEXT second-
\*     schedule batch (ArmRefusal) or finish batch (ArmFinishRefusal);
\* with COARSER rows: only the five boundary rows S1 R1 S2 R2 F.
\*
\* Production facts encoded (wait_sim_dst_model.rs `contract:` comments):
\*  (1) Reopen = lose process state, reopen Fjall, recover_and_resume, tick.
\*      From R1 it durably schedules wait 2 (-> W2); from R2 it appends the
\*      finish (-> Done). Recovery never meets a refusal (armed flags are lost).
\*  (2) A live runtime paused in R1/R2 after a refused batch is NOT re-driven
\*      by an idle Tick (a no-op); only Reopen makes progress.
\*  (3) An idle Tick with an empty queue fires a pending wait: every deadline is
\*      "now", so each pending wait is due (drive_one_ready_run).
\*  (4) Submit is a queue entry ("U"); admission happens at dispatch. The run is
\*      "unsubmitted" exactly while the journal is empty.
\*
\* Mapping onto StrictTimerRecovery on the shared subset (its journal length
\* -> this module's durable phase / live frame (pc, charged)):
\*   9 -> W1 (1,2); 10 -> R1 (2,2); 12 -> W2 (2,3); 13 -> R2 (3,3); 16 -> Done (3,4)
\* Strict `charged` = `executed`; Strict `Cold(h)` = Rec(journal) here. The
\* inclusion of Strict's reachable states is argued, not mechanically checked.
\*
\* ASSUMPTIONS: (A1) each batch is atomic and durable or absent (no torn
\* writes); R2 and Finished are separate batches. (A2) single writer.
\* (A3) REMOVED: a paused run is never re-driven by Tick (see (2)).
\* (A4) a refusal affects only the NEXT drive append of the armed kind and is
\* lost on Reopen. (A5) Finish charges one step (executed 4). (A6) no early
\* fires, cancellation, clocks, migration. The token of a wait is its schedule's
\* generation, re-derived by recovery, so "first" and "second" are stable names.
\* (A7) the harness pins all deadlines to "now".

CONSTANTS MaxReopen, MaxArm, QueueBound, MaxSubmit

VARIABLES journal, pc, executed, pending, queue, armS, armF,
          nReopen, nArm, nSub, act, out
vars == <<journal, pc, executed, pending, queue, armS, armF,
          nReopen, nArm, nSub, act, out>>

History == <<"S1", "R1", "S2", "R2", "F">>

Phase(j) == CASE Len(j) = 0 -> "New" [] Len(j) = 1 -> "W1" [] Len(j) = 2 -> "R1"
              [] Len(j) = 3 -> "W2" [] Len(j) = 4 -> "R2" [] OTHER -> "Done"
Paused(j) == Len(j) \in {2, 4}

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
\* The batch cold recovery appends (recover_and_resume + one tick).
NextBatch(j) == IF Len(j) = 2 THEN <<"S2">> ELSE IF Len(j) = 4 THEN <<"F">> ELSE <<>>

Init ==
    /\ journal = <<>> /\ pc = 0 /\ executed = 0 /\ pending = "none"
    /\ queue = <<>> /\ armS = FALSE /\ armF = FALSE
    /\ nReopen = 0 /\ nArm = 0 /\ nSub = 0 /\ act = "Init" /\ out = "None"

\* Enqueue: only the FIFO bound is checked here for Submit.
Submit ==
    /\ act' = "Submit"
    /\ IF Len(queue) < QueueBound
       THEN out' = "Accepted" /\ queue' = Append(queue, "U")
            /\ IF journal = <<>> THEN nSub' = nSub ELSE nSub < MaxSubmit /\ nSub' = nSub + 1
       ELSE out' = "QueueFull" /\ UNCHANGED <<queue, nSub>>
    /\ UNCHANGED <<journal, pc, executed, pending, armS, armF, nReopen, nArm>>

ArmRefusal ==
    /\ nArm < MaxArm /\ nArm' = nArm + 1
    /\ armS' = TRUE /\ UNCHANGED armF
    /\ act' = "ArmRefusal" /\ out' = "Accepted"
    /\ UNCHANGED <<journal, pc, executed, pending, queue, nReopen, nSub>>
ArmFinishRefusal ==
    /\ nArm < MaxArm /\ nArm' = nArm + 1
    /\ armF' = TRUE /\ UNCHANGED armS
    /\ act' = "ArmFinishRefusal" /\ out' = "Accepted"
    /\ UNCHANGED <<journal, pc, executed, pending, queue, nReopen, nSub>>

\* Enqueue check: authority first (a token that is not the pending generation
\* is rejected), then the FIFO bound.
Fire(t, letter, a) ==
    /\ act' = a
    /\ IF pending # t THEN out' = "InvalidTimerFire" /\ UNCHANGED queue
       ELSE IF Len(queue) >= QueueBound THEN out' = "QueueFull" /\ UNCHANGED queue
       ELSE out' = "Accepted" /\ queue' = Append(queue, letter)
    /\ UNCHANGED <<journal, pc, executed, pending, armS, armF, nReopen, nArm, nSub>>
FireFirst == Fire("first", "F", "FireFirst")
FireSecond == Fire("second", "S", "FireSecond")

\* Dispatch one command letter; q is the resulting queue.
Reject(o, q) ==
    /\ out' = o /\ queue' = q
    /\ UNCHANGED <<journal, pc, executed, pending, armS, armF>>

\* Resolution durable, then try the follow-up batch.
FollowSchedule(q) ==
    /\ queue' = q
    /\ IF armS
       THEN /\ out' = "Refused" /\ armS' = FALSE /\ UNCHANGED armF
            /\ journal' = journal \o <<"R1">>
            /\ pc' = 2 /\ executed' = executed /\ pending' = "none"
       ELSE /\ out' = "Accepted" /\ UNCHANGED <<armS, armF>>
            /\ journal' = journal \o <<"R1", "S2">>
            /\ pc' = 2 /\ executed' = executed + 1 /\ pending' = "second"
FollowFinish(q) ==
    /\ queue' = q
    /\ IF armF
       THEN /\ out' = "Refused" /\ armF' = FALSE /\ UNCHANGED armS
            /\ journal' = journal \o <<"R2">>
            /\ pc' = 3 /\ executed' = executed /\ pending' = "none"
       ELSE /\ out' = "Accepted" /\ UNCHANGED <<armS, armF>>
            /\ journal' = journal \o <<"R2", "F">>
            /\ pc' = 3 /\ executed' = executed + 1 /\ pending' = "none"

Dispatch(letter, q) ==
    IF letter = "U"
    THEN IF journal = <<>>
         THEN /\ journal' = <<"S1">> /\ pc' = 1 /\ executed' = 2 /\ pending' = "first"
              /\ queue' = q /\ out' = "Accepted" /\ UNCHANGED <<armS, armF>>
         ELSE Reject("Rejected", q)
    ELSE IF Tok(letter) # pending THEN Reject("InvalidTimerFire", q)
    ELSE IF pending = "first" THEN FollowSchedule(q) ELSE FollowFinish(q)

\* One tick: dispatch the head command; with an empty queue fire a pending
\* (always due) wait; otherwise (New, paused R1/R2, Done) a no-op.
Tick ==
    /\ act' = "Tick"
    /\ UNCHANGED <<nReopen, nArm, nSub>>
    /\ IF queue # <<>> THEN Dispatch(Head(queue), Tail(queue))
       ELSE IF pending = "first" THEN Dispatch("F", queue)
       ELSE IF pending = "second" THEN Dispatch("S", queue)
       ELSE /\ out' = "Accepted"
            /\ UNCHANGED <<journal, pc, executed, pending, queue, armS, armF>>

\* Process state (pc, executed, pending, queue, arms) is lost; Fjall reopens;
\* recovery and one tick complete a blocked run. A reopen of a blocked run
\* (R1/R2) is the service restart and is not charged against MaxReopen.
Reopen ==
    /\ Paused(journal) \/ nReopen < MaxReopen
    /\ nReopen' = IF Paused(journal) THEN nReopen ELSE nReopen + 1
    /\ journal' = journal \o NextBatch(journal)
    /\ pc' = RecPc(journal') /\ executed' = Sum(journal') /\ pending' = RecPending(journal')
    /\ queue' = <<>> /\ armS' = FALSE /\ armF' = FALSE
    /\ act' = "Reopen" /\ out' = "Accepted"
    /\ UNCHANGED <<nArm, nSub>>

Next == Submit \/ Tick \/ FireFirst \/ FireSecond \/ ArmRefusal \/ ArmFinishRefusal \/ Reopen
ReopenBlocked == Paused(journal) /\ Reopen
SubmitNew == journal = <<>> /\ Submit

\* FAIRNESS (liveness only): weak fairness on the first Submit, on Tick and on
\* Reopen of a blocked run. Accepted Submit enqueues AFTER admission (duplicates) are bounded by MaxSubmit: an
\* unbounded flood of duplicate Submits keeps the FIFO non-empty forever and
\* starves the idle tick (TLC counter-example), so Termination is claimed only
\* for a finite flood. Optional Reopen, ArmRefusal, ArmFinishRefusal are finite by
\* counters; stale/duplicate fires are unfair. WF(Tick) alone cannot leave R1/R2
\* (an idle tick there is a no-op), so WF(ReopenBlocked) is required: it says a
\* blocked process is eventually restarted. The blocked-run restart is not
\* counted in MaxReopen: if it were, exhausting MaxReopen could leave a run
\* blocked forever and Termination would be false.
Spec == Init /\ [][Next]_vars /\ WF_vars(SubmitNew) /\ WF_vars(Tick) /\ WF_vars(ReopenBlocked)

StateConstraint == nReopen <= MaxReopen /\ nArm <= MaxArm /\ nSub <= MaxSubmit /\ Len(queue) <= QueueBound

TypeOK ==
    /\ journal \in {SubSeq(History, 1, n) : n \in 0..5}
    /\ pc \in 0..3 /\ executed \in 0..4
    /\ pending \in {"none", "first", "second"}
    /\ queue \in Seq({"U", "F", "S"}) /\ Len(queue) <= QueueBound
    /\ armS \in BOOLEAN /\ armF \in BOOLEAN
    /\ nReopen \in 0..MaxReopen /\ nArm \in 0..MaxArm /\ nSub \in 0..MaxSubmit
    /\ act \in {"Init", "Submit", "Tick", "FireFirst", "FireSecond", "ArmRefusal",
                "ArmFinishRefusal", "Reopen"}
    /\ out \in {"None", "Accepted", "InvalidTimerFire", "Refused", "QueueFull", "Rejected"}

JournalPrefix == journal = SubSeq(History, 1, Len(journal))
AtMostOneResolution ==
    \A r \in {"R1", "R2"} : Len(SelectSeq(journal, LAMBDA x : x = r)) <= 1
NoResolutionWithoutSchedule ==
    /\ (\E i \in DOMAIN journal : journal[i] = "R1") => (\E i \in DOMAIN journal : journal[i] = "S1")
    /\ (\E i \in DOMAIN journal : journal[i] = "R2") => (\E i \in DOMAIN journal : journal[i] = "S2")
\* Recovery refinement mapping: the volatile frame always equals Rec(journal);
\* in particular after Reopen, of the NEW durable prefix.
VolatileIsRecOfDurable ==
    /\ pc = RecPc(journal) /\ executed = Sum(journal) /\ pending = RecPending(journal)
\* executed <= rows with durable evidence + 1 (SetConst leaves no row).
ExecutedBound == executed <= Len(journal) + 1

JournalGrows ==
    [][Len(journal) <= Len(journal') /\ SubSeq(journal', 1, Len(journal)) = journal]_vars
\* A rejected, stale or full-FIFO outcome never changes durable or frame state.
StaleNeverChangesJournal ==
    [][out' \in {"InvalidTimerFire", "QueueFull", "Rejected"} =>
        UNCHANGED <<journal, pc, executed, pending>>]_vars
RefusalLeavesOnlyResolution ==
    [][out' = "Refused" => (journal' = journal \o <<Last(journal')>> /\ Last(journal') \in {"R1", "R2"})]_vars
DispatchAuthority ==
    [][(act' = "Tick" /\ queue # <<>>) =>
        (queue' = Tail(queue) /\
         ((out' = "InvalidTimerFire") <=> (Head(queue) # "U" /\ Tok(Head(queue)) # pending)) /\
         ((out' = "Rejected") <=> (Head(queue) = "U" /\ journal # <<>>)))]_vars
EnqueueAuthority ==
    [][act' \in {"FireFirst", "FireSecond"} =>
        ((out' = "InvalidTimerFire") <=> pending # (IF act' = "FireFirst" THEN "first" ELSE "second"))
        /\ ((out' = "Accepted") => Len(queue') = Len(queue) + 1)
        /\ ((out' # "Accepted") => queue' = queue)]_vars
\* A full FIFO rejects at enqueue and leaves it unchanged.
FullQueueRejects ==
    [][(act' \in {"Submit", "FireFirst", "FireSecond"} /\ Len(queue) >= QueueBound /\ out' # "InvalidTimerFire")
        => (out' = "QueueFull" /\ queue' = queue)]_vars
\* Idle tick fires the pending wait; a paused run is not re-driven.
IdleTickFiresDue ==
    [][(act' = "Tick" /\ queue = <<>> /\ pending # "none") => Len(journal') > Len(journal)]_vars
PausedIdleTickIsNoop ==
    [][(act' = "Tick" /\ queue = <<>> /\ Paused(journal)) =>
        UNCHANGED <<journal, pc, executed, pending, queue, armS, armF>>]_vars
ReopenRebuilds ==
    [][act' = "Reopen" =>
        (journal' = journal \o NextBatch(journal) /\ queue' = <<>> /\ ~armS' /\ ~armF')]_vars

Termination == <>(Len(journal) = 5)
====
