---- MODULE RetryJournalProjection ----
EXTENDS RetryJournal

\* Keep the original variables and actions. Emit a row on each attempted
\* append from an insertion-only history. PrintT returns TRUE, so this
\* filter affects output only, including when duplicate budgets are spent.
EventCode(e) ==
    IF e = NullEvent THEN 0
    ELSE 8 * e.seq + 4 * e.attempt + 2 * e.action + e.step

Prior(i) == IF Len(appendHistory) < i THEN 0 ELSE EventCode(appendHistory[i])

ResultCode(r) ==
    CASE r = "Inserted" -> 1
      [] r = "DuplicateExactAccepted" -> 2
      [] r = "DuplicateRejected" -> 3
      [] r = "GapRejected" -> 4

Emit(e, mode) ==
    /\ Assert(attemptedEvent' = e, "wrong attempted event")
    /\ IF /\ acceptedDuplicateCount = 0 /\ rejectedDuplicateCount = 0
          /\ lastResult # "GapRejected"
       THEN PrintT(<<"retry-v1", Cardinality(Steps), Prior(1), Prior(2),
                   mode, EventCode(e), ResultCode(lastResult'),
                   EventCode(events'[<<1, 0>>]), EventCode(events'[<<1, 1>>])>>)
       ELSE TRUE

ProjectedNext ==
    \E e \in ActionFailedEvents :
        \/ /\ AppendUnpersisted(e)
           /\ Emit(e, 0)
        \/ /\ AppendQueuedUnpersisted(e)
           /\ Emit(e, 1)

ProjectedSpec == Init /\ [][ProjectedNext]_vars
====
