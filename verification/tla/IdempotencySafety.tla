------------------------------- MODULE IdempotencySafety -------------------------------

























EXTENDS Integers, FiniteSets, Sequences, TLC





CONSTANTS
    MaxRuns,          
    MaxActions,       
    MaxSeq,           
    NullDigest,       
    Digests           


RunIds == 1..MaxRuns
ActionIds == 1..MaxActions
SeqNums == 0..MaxSeq





LifecycleState == {"Pending", "Active", "WaitingAnswer", "Cancelled", "Completed", "Failed"}

JournalEventType == {"RunAccepted", "ActionCompleted",
                      "ActionFailed", "RunCancelled", "RunResumed",
                      "RunRetried", "RunAnswered", "RunFinished", "RunFailed",
                      "SequenceOverflow"}

IdempotencyClass == {"DeterministicPure", "IdempotentExternal", "AtLeastOnceExternal"}


JournalEvent(recType, runId, seqNum, digest, actionId, stepIdx) ==
    [type      |-> recType,
     run       |-> runId,
     seq       |-> seqNum,
     digest    |-> digest,
     actionId  |-> actionId,
     stepIdx   |-> stepIdx]





VARIABLES
    lifecycleState,    
    journal,           
    completedActions,  
    failedActions,     
    replayTracker,     
    nextSeq,           
    isCrashed          

vars == <<lifecycleState, journal, completedActions, failedActions, replayTracker, nextSeq, isCrashed>>

TerminalStates == {"Cancelled", "Completed", "Failed"}
Appendable(run) == nextSeq[run] < MaxSeq
AtSeqBoundary(run) == nextSeq[run] = MaxSeq
ResolvedActions(run) == completedActions[run] \cup failedActions[run]

TypeOK ==
  /\ lifecycleState \in [RunIds -> LifecycleState]
  /\ journal \in [RunIds -> Seq([type: JournalEventType, run: RunIds, seq: SeqNums,
                                 digest: Digests \cup {NullDigest},
                                 actionId: 0..MaxActions, stepIdx: 0..MaxActions])]
  /\ completedActions \in [RunIds -> SUBSET (ActionIds \X (0..MaxActions) \X Digests)]
  /\ failedActions \in [RunIds -> SUBSET (ActionIds \X (0..MaxActions) \X Digests)]
  /\ replayTracker \in [RunIds -> SUBSET (ActionIds \X (0..MaxActions))]
  /\ nextSeq \in [RunIds -> SeqNums]
  /\ isCrashed \in [RunIds -> BOOLEAN]





Init ==
    /\ lifecycleState = [r \in RunIds |-> "Pending"]
    /\ journal = [r \in RunIds |-> << >>]
    /\ completedActions = [r \in RunIds |-> {}]
    /\ failedActions = [r \in RunIds |-> {}]
    /\ replayTracker = [r \in RunIds |-> {}]
    /\ nextSeq = [r \in RunIds |-> 0]
    /\ isCrashed = [r \in RunIds |-> FALSE]






AcceptRun(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] = "Pending"
    /\ Appendable(run)
    /\ lifecycleState' = [lifecycleState EXCEPT ![run] = "Active"]
    /\ journal' = [journal EXCEPT ![run] = Append(@,
        JournalEvent("RunAccepted", run, nextSeq[run], NullDigest, 0, 0))]
    /\ nextSeq' = [nextSeq EXCEPT ![run] = @ + 1]
    /\ UNCHANGED <<completedActions, failedActions, replayTracker, isCrashed>>


CompleteAction(run, action, step, digest) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ action \in ActionIds
    /\ step \in 0..MaxActions
    /\ digest \in Digests
    /\ lifecycleState[run] = "Active"
    /\ Appendable(run)
    /\ \A d \in Digests: <<action, step, d>> \notin ResolvedActions(run)
    /\ completedActions' = [completedActions EXCEPT ![run] =
        @ \cup {<<action, step, digest>>}]
    /\ replayTracker' = [replayTracker EXCEPT ![run] =
        @ \cup {<<action, step>>}]
    /\ journal' = [journal EXCEPT ![run] = Append(@,
        JournalEvent("ActionCompleted", run, nextSeq[run], digest, action, step))]
    /\ nextSeq' = [nextSeq EXCEPT ![run] = @ + 1]
    /\ UNCHANGED <<failedActions, lifecycleState, isCrashed>>


CompleteActionDuplicate(run, action, step, digest) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ action \in ActionIds
    /\ step \in 0..MaxActions
    /\ digest \in Digests
    /\ <<action, step, digest>> \in completedActions[run]
    /\ UNCHANGED vars
    


CompleteActionDivergent(run, action, step, oldDigest, newDigest) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ action \in ActionIds
    /\ step \in 0..MaxActions
    /\ oldDigest \in Digests
    /\ newDigest \in Digests
    /\ oldDigest # newDigest
    /\ <<action, step, oldDigest>> \in ResolvedActions(run)
    /\ UNCHANGED vars
    


FailAction(run, action, step, digest) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ action \in ActionIds
    /\ step \in 0..MaxActions
    /\ digest \in Digests
    /\ lifecycleState[run] = "Active"
    /\ Appendable(run)
    /\ \A d \in Digests: <<action, step, d>> \notin ResolvedActions(run)
    /\ failedActions' = [failedActions EXCEPT ![run] =
        @ \cup {<<action, step, digest>>}]
    /\ replayTracker' = [replayTracker EXCEPT ![run] =
        @ \cup {<<action, step>>}]
    /\ journal' = [journal EXCEPT ![run] = Append(@,
        JournalEvent("ActionFailed", run, nextSeq[run], digest, action, step))]
    /\ nextSeq' = [nextSeq EXCEPT ![run] = @ + 1]
    /\ UNCHANGED <<completedActions, lifecycleState, isCrashed>>


FailActionDuplicate(run, action, step, digest) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ action \in ActionIds
    /\ step \in 0..MaxActions
    /\ digest \in Digests
    /\ <<action, step, digest>> \in failedActions[run]
    /\ UNCHANGED vars
    


CancelRun(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] \in {"Active", "WaitingAnswer"}
    /\ Appendable(run)
    /\ lifecycleState' = [lifecycleState EXCEPT ![run] = "Cancelled"]
    /\ journal' = [journal EXCEPT ![run] = Append(@,
        JournalEvent("RunCancelled", run, nextSeq[run], NullDigest, 0, 0))]
    /\ nextSeq' = [nextSeq EXCEPT ![run] = @ + 1]
    /\ UNCHANGED <<completedActions, failedActions, replayTracker, isCrashed>>


CancelDuplicate(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] = "Cancelled"
    /\ UNCHANGED vars
    


CancelOnTerminal(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] \in {"Completed", "Failed"}
    /\ UNCHANGED vars
    


ResumeRun(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] \in {"Active", "WaitingAnswer"}
    /\ Appendable(run)
    /\ lifecycleState' = [lifecycleState EXCEPT ![run] = "Active"]
    /\ journal' = [journal EXCEPT ![run] = Append(@,
        JournalEvent("RunResumed", run, nextSeq[run], NullDigest, 0, 0))]
    /\ nextSeq' = [nextSeq EXCEPT ![run] = @ + 1]
    /\ UNCHANGED <<completedActions, failedActions, replayTracker, isCrashed>>


ResumeOnCompleted(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] = "Completed"
    /\ UNCHANGED vars
    


FinishRun(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] = "Active"
    /\ Appendable(run)
    /\ lifecycleState' = [lifecycleState EXCEPT ![run] = "Completed"]
    /\ journal' = [journal EXCEPT ![run] = Append(@,
        JournalEvent("RunFinished", run, nextSeq[run], NullDigest, 0, 0))]
    /\ nextSeq' = [nextSeq EXCEPT ![run] = @ + 1]
    /\ UNCHANGED <<completedActions, failedActions, replayTracker, isCrashed>>




SequenceOverflowFailSafe(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ lifecycleState[run] \notin TerminalStates
    /\ AtSeqBoundary(run)
    /\ lifecycleState' = [lifecycleState EXCEPT ![run] = "Failed"]
    /\ journal' = [journal EXCEPT ![run] = Append(@,
        JournalEvent("SequenceOverflow", run, nextSeq[run], NullDigest, 0, 0))]
    /\ nextSeq' = [nextSeq EXCEPT ![run] = MaxSeq]
    /\ UNCHANGED <<completedActions, failedActions, replayTracker, isCrashed>>


Crash(run) ==
    /\ run \in RunIds
    /\ ~isCrashed[run]
    /\ isCrashed' = [isCrashed EXCEPT ![run] = TRUE]
    /\ completedActions' = [completedActions EXCEPT ![run] = {}]
    /\ failedActions' = [failedActions EXCEPT ![run] = {}]
    /\ replayTracker' = [replayTracker EXCEPT ![run] = {}]
    /\ lifecycleState' = lifecycleState
    /\ UNCHANGED <<journal, nextSeq>>


GetStateFromEvent(e) ==
    CASE e.type = "RunAccepted" -> "Active"
      [] e.type = "ActionCompleted" -> "Active"
      [] e.type = "ActionFailed" -> "Failed"
      [] e.type = "RunCancelled" -> "Cancelled"
      [] e.type = "RunResumed" -> "Active"
      [] e.type = "RunRetried" -> "Active"
      [] e.type = "RunAnswered" -> "WaitingAnswer"
      [] e.type = "RunFinished" -> "Completed"
      [] e.type = "RunFailed" -> "Failed"
      [] e.type = "SequenceOverflow" -> "Failed"
      [] OTHER -> "Pending"

Recover(run) ==
    /\ run \in RunIds
    /\ isCrashed[run]
    /\ LET reconstructedCompletedActions ==
            { <<journal[run][i].actionId, journal[run][i].stepIdx, journal[run][i].digest>> :
                i \in { j \in DOMAIN journal[run] : journal[run][j].type = "ActionCompleted" } }
           reconstructedFailedActions ==
            { <<journal[run][i].actionId, journal[run][i].stepIdx, journal[run][i].digest>> :
                i \in { j \in DOMAIN journal[run] : journal[run][j].type = "ActionFailed" } }
           reconstructedReplayTracker ==
            { <<journal[run][i].actionId, journal[run][i].stepIdx>> :
                i \in { j \in DOMAIN journal[run] : journal[run][j].type \in {"ActionCompleted", "ActionFailed"} } }
           reconstructedLifecycleState ==
            IF journal[run] = << >> THEN "Pending"
            ELSE GetStateFromEvent(journal[run][Len(journal[run])])
       IN
        /\ completedActions' = [completedActions EXCEPT ![run] = reconstructedCompletedActions]
        /\ failedActions' = [failedActions EXCEPT ![run] = reconstructedFailedActions]
       /\ replayTracker' = [replayTracker EXCEPT ![run] = reconstructedReplayTracker]
       /\ lifecycleState' = [lifecycleState EXCEPT ![run] = reconstructedLifecycleState]
       /\ isCrashed' = [isCrashed EXCEPT ![run] = FALSE]
       /\ UNCHANGED <<journal, nextSeq>>





Next ==
    \/ (\E run \in RunIds: AcceptRun(run))
    \/ (\E run \in RunIds, action \in ActionIds, step \in 0..MaxActions, digest \in Digests:
        CompleteAction(run, action, step, digest))
    \/ (\E run \in RunIds, action \in ActionIds, step \in 0..MaxActions, digest \in Digests:
        CompleteActionDuplicate(run, action, step, digest))
    \/ (\E run \in RunIds, action \in ActionIds, step \in 0..MaxActions,
        oldDigest, newDigest \in Digests:
        CompleteActionDivergent(run, action, step, oldDigest, newDigest))
    \/ (\E run \in RunIds, action \in ActionIds, step \in 0..MaxActions, digest \in Digests:
        FailAction(run, action, step, digest))
    \/ (\E run \in RunIds, action \in ActionIds, step \in 0..MaxActions, digest \in Digests:
        FailActionDuplicate(run, action, step, digest))
    \/ (\E run \in RunIds: CancelRun(run))
    \/ (\E run \in RunIds: CancelDuplicate(run))
    \/ (\E run \in RunIds: CancelOnTerminal(run))
    \/ (\E run \in RunIds: ResumeRun(run))
    \/ (\E run \in RunIds: ResumeOnCompleted(run))
    \/ (\E run \in RunIds: FinishRun(run))
    \/ (\E run \in RunIds: SequenceOverflowFailSafe(run))
    \/ (\E run \in RunIds: Crash(run))
    \/ (\E run \in RunIds: Recover(run))


Spec == Init /\ [][Next]_vars







NoDuplicateJournalEvents ==
    \A run \in RunIds:
        \A i, j \in DOMAIN journal[run]:
            (i # j) => (journal[run][i].seq # journal[run][j].seq)




DigestBinding ==
    \A run \in RunIds:
        \A a1, a2 \in ResolvedActions(run):
            (a1[1] = a2[1] /\ a1[2] = a2[2]) => (a1[3] = a2[3])




TerminalStateInvariant ==
    \A run \in RunIds:
        lifecycleState[run] \in LifecycleState




NoReplayOfResolvedActions ==
    \A run \in RunIds:
        \A action \in ActionIds, step \in 0..MaxActions:
            <<action, step>> \in replayTracker[run]
                => \E digest \in Digests:
                    <<action, step, digest>> \in ResolvedActions(run)

NoSuccessFailureConflict ==
    \A run \in RunIds:
        \A action \in ActionIds, step \in 0..MaxActions:
            ~(\E d1, d2 \in Digests:
                <<action, step, d1>> \in completedActions[run]
                /\ <<action, step, d2>> \in failedActions[run])


JournalSeqMonotonicity ==
    \A run \in RunIds:
        \A i, j \in DOMAIN journal[run]:
            (i < j) => (journal[run][i].seq < journal[run][j].seq)

SeqWithinBound ==
    /\ nextSeq \in [RunIds -> SeqNums]
    /\ \A run \in RunIds:
        \A i \in DOMAIN journal[run]: journal[run][i].seq \in SeqNums

OverflowIsTerminalFailSafe ==
    \A run \in RunIds:
        (AtSeqBoundary(run) /\ lifecycleState[run] \notin TerminalStates /\ ~isCrashed[run])
            => ENABLED SequenceOverflowFailSafe(run)

TerminalHasNoNormalAppendEnabled ==
    \A run \in RunIds:
        lifecycleState[run] \in TerminalStates =>
            /\ \A action \in ActionIds, step \in 0..MaxActions, digest \in Digests:
                ~ENABLED CompleteAction(run, action, step, digest)
            /\ \A action \in ActionIds, step \in 0..MaxActions, digest \in Digests:
                ~ENABLED FailAction(run, action, step, digest)
            /\ ~ENABLED CancelRun(run)
            /\ ~ENABLED ResumeRun(run)
            /\ ~ENABLED FinishRun(run)
            /\ ~ENABLED SequenceOverflowFailSafe(run)








TerminalStateFinality ==
    \A run \in RunIds:
        \A terminal \in TerminalStates:
            [](lifecycleState[run] = terminal => [](lifecycleState[run] = terminal))

TerminalExactStepFinality ==
    [][\A run \in RunIds:
        lifecycleState[run] \in TerminalStates => lifecycleState'[run] = lifecycleState[run]]_vars




MonotonicCompletedActions ==
    [][\A run \in RunIds: ~isCrashed'[run] => completedActions[run] \subseteq completedActions'[run]]_vars

MonotonicFailedActions ==
    [][\A run \in RunIds: ~isCrashed'[run] => failedActions[run] \subseteq failedActions'[run]]_vars


EventualConsistency ==
    \A run \in RunIds:
        <>(lifecycleState[run] \in {"Completed", "Cancelled", "Failed"})


RecoveryCorrectness ==
    \A run \in RunIds:
        [] (~isCrashed[run] =>
            /\ completedActions[run] =
                { <<journal[run][i].actionId, journal[run][i].stepIdx, journal[run][i].digest>> :
                    i \in { j \in DOMAIN journal[run] : journal[run][j].type = "ActionCompleted" } }
            /\ failedActions[run] =
                { <<journal[run][i].actionId, journal[run][i].stepIdx, journal[run][i].digest>> :
                    i \in { j \in DOMAIN journal[run] : journal[run][j].type = "ActionFailed" } })





FairSpec == Spec /\ WF_vars(Next)

===============================================================================
