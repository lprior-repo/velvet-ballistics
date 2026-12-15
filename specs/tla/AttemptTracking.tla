---- MODULE AttemptTracking ----
EXTENDS Naturals, Sequences, FiniteSets

\* One run attempt, one action per step, no failures of the journal itself.
\* Model authentic current tickets and lower positive attempts for the same
\* pending action. Capacity, key, sequence and fencing checks are assumed.
CONSTANT RunId, StepId, ActionId, MaxAttempts, MaxEvents

VARIABLES journal, latest_attempt, pending, stale_request
vars == <<journal, latest_attempt, pending, stale_request>>
keys == RunId \X StepId

Event(kind, run, step, action, attempt) ==
    [type |-> kind, run |-> run, step |-> step, action |-> action, attempt |-> attempt]

Schedule(run, step, action, attempt) ==
    Event("ActionScheduled", run, step, action, attempt)

Init ==
    /\ journal = <<>>
    /\ latest_attempt = [key \in keys |-> 0]
    /\ pending = {}
    /\ stale_request = {}

\* A completed step may be visited again. Normalizing a fresh ticket
\* preserves its per-step counter. Only retry raises an existing attempt.
ScheduleAction(run, step, action, attempt) ==
    /\ Len(journal) < MaxEvents
    /\ \A t \in pending : t.run # run
    /\ ~\E i \in DOMAIN journal :
          /\ journal[i].run = run /\ journal[i].type = "ActionFailed"
          /\ journal[i].attempt = MaxAttempts
    /\ LET old == latest_attempt[<<run, step>>]
           ticket == Schedule(run, step, action, attempt)
       IN /\ attempt = IF old = 0 THEN 1 ELSE old
          /\ journal' = Append(journal, ticket)
          /\ pending' = pending \cup {ticket}
    /\ latest_attempt' = [latest_attempt EXCEPT ![<<run, step>>] = attempt]
    /\ stale_request' = {}

IsStale(run, step, attempt) ==
    attempt < latest_attempt[<<run, step>>]

\* Rejection is observable in the model, never a durable journal event.
CompleteAction(run, step, action, attempt, success) ==
    /\ success
    /\ Len(journal) < MaxEvents
    /\ IF IsStale(run, step, attempt)
       THEN /\ stale_request' = {Event("ActionCompleted", run, step, action, attempt)}
            /\ UNCHANGED <<journal, latest_attempt, pending>>
       ELSE /\ journal' = Append(journal, Event("ActionCompleted", run, step, action, attempt))
            /\ pending' = pending \ {Schedule(run, step, action, attempt)}
            /\ stale_request' = {}
            /\ UNCHANGED latest_attempt

\* Explicit zero-delay retries publish failure and the next schedule in
\* one batch. At capacity the failure ends this run.
FailAction(run, step, action, attempt) ==
    LET failed == Append(journal, Event("ActionFailed", run, step, action, attempt))
        rest == pending \ {Schedule(run, step, action, attempt)}
        retry == Schedule(run, step, action, attempt + 1)
    IN /\ stale_request' = {}
       /\ IF attempt < MaxAttempts
          THEN /\ Len(journal) + 2 <= MaxEvents
               /\ journal' = Append(failed, retry)
               /\ pending' = rest \cup {retry}
               /\ latest_attempt' = [latest_attempt EXCEPT ![<<run, step>>] = attempt + 1]
          ELSE /\ Len(journal) < MaxEvents
               /\ journal' = failed
               /\ pending' = rest
               /\ UNCHANGED latest_attempt

Next ==
    \/ \E r \in RunId, s \in StepId, a \in ActionId, n \in 1..MaxAttempts :
           ScheduleAction(r, s, a, n)
    \/ \E t \in pending :
           \/ \E n \in 1..t.attempt : CompleteAction(t.run, t.step, t.action, n, TRUE)
           \/ FailAction(t.run, t.step, t.action, t.attempt)
    \/ Len(journal) = MaxEvents /\ UNCHANGED vars

Spec == Init /\ [][Next]_vars
StateConstraint == Len(journal) <= MaxEvents

\* A resolution must consume the last open schedule of its run as of i.
\* Later retries must never invalidate an earlier legitimate completion.
StaleCompletionRejected ==
    \A i \in DOMAIN journal :
        LET e == journal[i]
        IN e.type \in {"ActionCompleted", "ActionFailed"} =>
            \E j \in 1..(i - 1) :
                /\ journal[j] = Schedule(e.run, e.step, e.action, e.attempt)
                /\ \A k \in (j + 1)..(i - 1) : journal[k].run # e.run

\* Reconstruct the open tickets without consulting the live set.
PendingMatchesHistory ==
    pending = {journal[i] : i \in {j \in DOMAIN journal :
        /\ journal[j].type = "ActionScheduled"
        /\ \A k \in (j + 1)..Len(journal) : journal[k].run # journal[j].run}}

\* In this retry policy, only a failure advances the next schedule.
ExpectedAttempt(i) ==
    1 + Cardinality({j \in 1..(i - 1) :
        /\ journal[j].type = "ActionFailed"
        /\ journal[j].run = journal[i].run
        /\ journal[j].step = journal[i].step})

\* Compare every step's counter with the greatest attempt in its history.
AttemptMonotonic ==
    \A key \in keys :
        LET indices == {i \in DOMAIN journal :
                         <<journal[i].run, journal[i].step>> = key /\
                         journal[i].type = "ActionScheduled"}
        IN /\ latest_attempt[key] \in 0..MaxAttempts
           /\ latest_attempt[key] \in {0} \cup {journal[i].attempt : i \in indices}
           /\ \A i \in indices :
                 /\ journal[i].attempt = ExpectedAttempt(i)
                 /\ journal[i].attempt <= latest_attempt[key]

\* Independently classify older requests by the pending ticket. Rejection
\* must preserve the full state of both runs and record which request lost.
StalePreservesState ==
    [][\A t \in pending : \A n \in 1..(t.attempt - 1) :
        CompleteAction(t.run, t.step, t.action, n, TRUE) =>
            /\ stale_request' = {Event("ActionCompleted", t.run, t.step, t.action, n)}
            /\ UNCHANGED <<journal, latest_attempt, pending>>]_vars

CurrentCompletionAccepted ==
    [][\A t \in pending :
        CompleteAction(t.run, t.step, t.action, t.attempt, TRUE) =>
            /\ journal' = Append(journal, [t EXCEPT !.type = "ActionCompleted"])
            /\ pending' = pending \ {t}
            /\ stale_request' = {}
            /\ UNCHANGED latest_attempt]_vars

CountersNeverDecrease ==
    [][\A key \in keys : latest_attempt'[key] >= latest_attempt[key]]_vars

====
