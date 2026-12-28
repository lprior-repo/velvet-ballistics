










---- MODULE RetryJournal ----

EXTENDS Integers, Sequences, TLC, FiniteSets

CONSTANT RunId, SeqId, StepId, AttemptId

\* eventKeys tracks committed (run, seq) keys visible to the next append.
\* Each queued append models one single-event batch through commit. Exact
\* matches against committed rows succeed without an insert. Two staged
\* keys in the same batch would hit DuplicateStagedKey in stage_queued_event
\* and are outside this model, as are I/O errors, sync and crash durability.
\* Only ActionFailed events vary. Other payload fields are held fixed.

VARIABLES
    events,
    eventKeys,
    lastResult,
    attemptedEvent,
    insertedCount,
    acceptedDuplicateCount,
    rejectedDuplicateCount,
    appendHistory

Runs == RunId
Seqs == SeqId
Steps == StepId
Attempts == AttemptId
Actions == {0, 1}

RunSeqKeys == Runs \X Seqs
ResultKinds == {"None", "Inserted", "DuplicateExactAccepted", "DuplicateRejected", "GapRejected"}

NullEvent == [type |-> "Null",
              run |-> CHOOSE r \in Runs : TRUE,
              seq |-> CHOOSE s \in Seqs : TRUE,
              action |-> CHOOSE id \in Actions : TRUE,
              step |-> CHOOSE st \in Steps : TRUE,
              attempt |-> CHOOSE a \in Attempts : TRUE]

ActionFailedEvents ==
    { [type |-> "ActionFailed", run |-> r, seq |-> s, action |-> id,
       step |-> st, attempt |-> a] :
        r \in Runs, s \in Seqs, id \in Actions, st \in Steps, a \in Attempts }

EventDomain == ActionFailedEvents \cup {NullEvent}

EventKey(e) == <<e.run, e.seq>>

\* A row continues its run when it is the first one or follows one that is there.
Continues(k) == k[2] = 0 \/ <<k[1], k[2] - 1>> \in eventKeys

vars == <<events, eventKeys, lastResult, attemptedEvent,
          insertedCount, acceptedDuplicateCount, rejectedDuplicateCount, appendHistory>>

Init ==
    /\ eventKeys = {}
    /\ events = [k \in RunSeqKeys |-> NullEvent]
    /\ lastResult = "None"
    /\ attemptedEvent = NullEvent
    /\ insertedCount = 0
    /\ acceptedDuplicateCount = 0
    /\ rejectedDuplicateCount = 0
    /\ appendHistory = <<>>

AppendUnpersisted(e) ==
    LET k == EventKey(e) IN
    /\ attemptedEvent' = e
    /\ IF k \notin eventKeys /\ ~Continues(k) THEN
        /\ lastResult' = "GapRejected"
        /\ UNCHANGED <<events, eventKeys, insertedCount, acceptedDuplicateCount,
                       rejectedDuplicateCount, appendHistory>>
       ELSE IF k \notin eventKeys THEN
        /\ eventKeys' = eventKeys \cup {k}
        /\ events' = [events EXCEPT ![k] = e]
        /\ lastResult' = "Inserted"
        /\ insertedCount' = insertedCount + 1
        /\ appendHistory' = Append(appendHistory, e)
        /\ UNCHANGED <<acceptedDuplicateCount, rejectedDuplicateCount>>
       ELSE
        /\ eventKeys' = eventKeys
        /\ events' = events
        /\ lastResult' = "DuplicateRejected"
        /\ rejectedDuplicateCount' = rejectedDuplicateCount + 1
        /\ UNCHANGED <<insertedCount, acceptedDuplicateCount, appendHistory>>

AppendQueuedUnpersisted(e) ==
    LET k == EventKey(e) IN
    /\ attemptedEvent' = e
    /\ IF k \notin eventKeys /\ ~Continues(k) THEN
        /\ lastResult' = "GapRejected"
        /\ UNCHANGED <<events, eventKeys, insertedCount, acceptedDuplicateCount,
                       rejectedDuplicateCount, appendHistory>>
       ELSE IF k \notin eventKeys THEN
        /\ eventKeys' = eventKeys \cup {k}
        /\ events' = [events EXCEPT ![k] = e]
        /\ lastResult' = "Inserted"
        /\ insertedCount' = insertedCount + 1
        /\ appendHistory' = Append(appendHistory, e)
        /\ UNCHANGED <<acceptedDuplicateCount, rejectedDuplicateCount>>
       ELSE IF events[k] = e THEN
        /\ eventKeys' = eventKeys
        /\ events' = events
        /\ lastResult' = "DuplicateExactAccepted"
        /\ acceptedDuplicateCount' = acceptedDuplicateCount + 1
        /\ UNCHANGED <<insertedCount, rejectedDuplicateCount, appendHistory>>
       ELSE
        /\ eventKeys' = eventKeys
        /\ events' = events
        /\ lastResult' = "DuplicateRejected"
        /\ rejectedDuplicateCount' = rejectedDuplicateCount + 1
        /\ UNCHANGED <<insertedCount, acceptedDuplicateCount, appendHistory>>

Next ==
    \E e \in ActionFailedEvents :
        \/ AppendUnpersisted(e)
        \/ AppendQueuedUnpersisted(e)

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ eventKeys \subseteq RunSeqKeys
    /\ events \in [RunSeqKeys -> EventDomain]
    /\ lastResult \in ResultKinds
    /\ attemptedEvent \in EventDomain
    /\ insertedCount \in Nat
    /\ acceptedDuplicateCount \in Nat
    /\ rejectedDuplicateCount \in Nat
    /\ appendHistory \in Seq(ActionFailedEvents)

StoredEventsHaveTheirOwnKey ==
    \A k \in eventKeys : EventKey(events[k]) = k

AbsentKeysAreNull ==
    \A k \in RunSeqKeys \ eventKeys : events[k] = NullEvent

RowsHaveNoHole ==
    \A k \in eventKeys : \A below \in Seqs : below < k[2] => <<k[1], below>> \in eventKeys

InsertedCountEqualsStoredKeyCount ==
    insertedCount = Cardinality(eventKeys)

AcceptedQueuedDuplicateDoesNotInsert ==
    lastResult = "DuplicateExactAccepted" => insertedCount = Cardinality(eventKeys)

AcceptedDuplicateMatchesStoredEvent ==
    lastResult = "DuplicateExactAccepted" =>
        /\ EventKey(attemptedEvent) \in eventKeys
        /\ events[EventKey(attemptedEvent)] = attemptedEvent

HistoryMatchesStoredKeys ==
    /\ Len(appendHistory) = Cardinality(eventKeys)
    /\ \A i, j \in 1..Len(appendHistory) :
        i # j => EventKey(appendHistory[i]) # EventKey(appendHistory[j])
    /\ \A i \in 1..Len(appendHistory) :
        events[EventKey(appendHistory[i])] = appendHistory[i]

SameStepAttemptDifferentSeqCanCoexist ==
    \A i, j \in 1..Len(appendHistory) :
        /\ appendHistory[i].run = appendHistory[j].run
        /\ appendHistory[i].step = appendHistory[j].step
        /\ appendHistory[i].attempt = appendHistory[j].attempt
        /\ appendHistory[i].seq # appendHistory[j].seq
        => /\ EventKey(appendHistory[i]) \in eventKeys
           /\ EventKey(appendHistory[j]) \in eventKeys
           /\ events[EventKey(appendHistory[i])] = appendHistory[i]
           /\ events[EventKey(appendHistory[j])] = appendHistory[j]

StateConstraint ==
    /\ acceptedDuplicateCount <= 1
    /\ rejectedDuplicateCount <= 1

THEOREM Spec => []TypeOK
THEOREM Spec => []StoredEventsHaveTheirOwnKey
THEOREM Spec => []AbsentKeysAreNull
THEOREM Spec => []RowsHaveNoHole
THEOREM Spec => []InsertedCountEqualsStoredKeyCount
THEOREM Spec => []AcceptedQueuedDuplicateDoesNotInsert
THEOREM Spec => []AcceptedDuplicateMatchesStoredEvent
THEOREM Spec => []HistoryMatchesStoredKeys
THEOREM Spec => []SameStepAttemptDifferentSeqCanCoexist

====
