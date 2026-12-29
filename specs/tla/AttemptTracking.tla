---- MODULE AttemptTracking ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

CONSTANT RunId, StepId, ActionId, MaxAttempts, MaxEvents

VARIABLES journal, latest_attempt, pending, stale_request
vars == <<journal, latest_attempt, pending, stale_request>>
keys == RunId \X StepId

Event(kind, run, step, action, attempt) ==
    [type |-> kind, run |-> run, step |-> step, action |-> action, attempt |-> attempt]

EventKindCode(kind) == CASE kind = "ActionScheduled" -> "S"
                           [] kind = "ActionCompleted" -> "C"
                           [] kind = "ActionFailed" -> "F"
EventCode(e) == EventKindCode(e.type) \o ToString(e.run) \o ToString(e.step)
                \o ToString(e.action) \o ToString(e.attempt)
RECURSIVE JournalCode(_, _)
JournalCode(events, i) == IF i > Len(events)
                         THEN ""
                         ELSE IF i = Len(events)
                              THEN EventCode(events[i])
                              ELSE EventCode(events[i]) \o "." \o JournalCode(events, i + 1)
PendingAttempt(open, run, step) ==
    IF \E t \in open : t.run = run /\ t.step = step
    THEN ToString((CHOOSE t \in open : t.run = run /\ t.step = step).attempt)
    ELSE "0"
PendingCode(open) == PendingAttempt(open, 1, 1) \o PendingAttempt(open, 1, 2)
               \o PendingAttempt(open, 2, 1) \o PendingAttempt(open, 2, 2)
StaleCode(refused) == IF refused = {} THEN "0"
                     ELSE EventCode(CHOOSE e \in refused : TRUE)
StateCode(events, attempts, open, refused) ==
    JournalCode(events, 1) \o "!" \o ToString(attempts[<<1, 1>>])
    \o ToString(attempts[<<1, 2>>]) \o ToString(attempts[<<2, 1>>])
    \o ToString(attempts[<<2, 2>>]) \o "!" \o PendingCode(open) \o "!" \o StaleCode(refused)
TraceEdge(input, result) ==
    PrintT("VBROW:" \o StateCode(journal, latest_attempt, pending, stale_request)
           \o "|" \o EventCode(input) \o "|" \o result \o "|"
           \o StateCode(journal', latest_attempt', pending', stale_request'))

Schedule(run, step, action, attempt) ==
    Event("ActionScheduled", run, step, action, attempt)

Init ==
    /\ journal = <<>>
    /\ latest_attempt = [key \in keys |-> 0]
    /\ pending = {}
    /\ stale_request = {}

\* Every request is a new call of its step, such as the next pass of a loop or an
\* operator redrive. A new call starts at action attempt one; retries within that
\* call advance the attempt. Historical higher attempts remain readable in replay.
ScheduleAction(run, step, action, requested_attempt) ==
    /\ Len(journal) < MaxEvents
    /\ requested_attempt = 1
    /\ requested_attempt \in 1..MaxAttempts
    /\ \A t \in pending : t.run # run
    /\ ~\E i \in DOMAIN journal :
          /\ journal[i].run = run /\ journal[i].type = "ActionFailed"
          /\ journal[i].attempt = MaxAttempts
    /\ LET ticket == Schedule(run, step, action, requested_attempt)
       IN /\ journal' = Append(journal, ticket)
          /\ pending' = pending \cup {ticket}
          /\ latest_attempt' = [latest_attempt EXCEPT ![<<run, step>>] = requested_attempt]
    /\ stale_request' = {}
    /\ TraceEdge(Schedule(run, step, action, requested_attempt), "S")

IsStale(run, step, attempt) ==
    attempt < latest_attempt[<<run, step>>]

CompleteAction(run, step, action, attempt, success) ==
    /\ success
    /\ IF IsStale(run, step, attempt)
       THEN /\ stale_request' = {Event("ActionCompleted", run, step, action, attempt)}
            /\ UNCHANGED <<journal, latest_attempt, pending>>
            /\ TraceEdge(Event("ActionCompleted", run, step, action, attempt), "R")
       ELSE /\ Len(journal) < MaxEvents
            /\ journal' = Append(journal, Event("ActionCompleted", run, step, action, attempt))
            /\ pending' = pending \ {Schedule(run, step, action, attempt)}
            /\ stale_request' = {}
            /\ UNCHANGED latest_attempt
            /\ TraceEdge(Event("ActionCompleted", run, step, action, attempt), "A")

FailAction(run, step, action, attempt) ==
    LET failed == Append(journal, Event("ActionFailed", run, step, action, attempt))
        rest == pending \ {Schedule(run, step, action, attempt)}
        retry == Schedule(run, step, action, attempt + 1)
    IN /\ Len(journal) < MaxEvents
       /\ attempt = latest_attempt[<<run, step>>]
       /\ stale_request' = {}
       /\ IF attempt < MaxAttempts
           THEN /\ Len(journal) + 2 <= MaxEvents
                /\ journal' = Append(failed, retry)
                /\ pending' = rest \cup {retry}
                /\ latest_attempt' = [latest_attempt EXCEPT ![<<run, step>>] = attempt + 1]
                /\ TraceEdge(Event("ActionFailed", run, step, action, attempt), "Y")
           ELSE /\ Len(journal) < MaxEvents
                /\ journal' = failed
                /\ pending' = rest
                /\ UNCHANGED latest_attempt
                /\ TraceEdge(Event("ActionFailed", run, step, action, attempt), "X")

Next ==
    \/ \E r \in RunId, s \in StepId, a \in ActionId :
           ScheduleAction(r, s, a, 1)
    \/ \E t \in pending :
           \/ \E n \in 1..t.attempt : CompleteAction(t.run, t.step, t.action, n, TRUE)
           \/ FailAction(t.run, t.step, t.action, t.attempt)
    \/ Len(journal) = MaxEvents /\ UNCHANGED vars

Commit == Next /\ Len(journal') > Len(journal)
Spec == Init /\ [][Next]_vars /\ WF_vars(Commit)
HistoryFills == <> (Len(journal) = MaxEvents)
StateConstraint == Len(journal) <= MaxEvents

StaleCompletionRejected ==
    \A i \in DOMAIN journal :
        LET e == journal[i]
        IN e.type \in {"ActionCompleted", "ActionFailed"} =>
            \E j \in 1..(i - 1) :
                /\ journal[j] = Schedule(e.run, e.step, e.action, e.attempt)
                /\ \A k \in (j + 1)..(i - 1) : journal[k].run # e.run

PendingMatchesHistory ==
    pending = {journal[i] : i \in {j \in DOMAIN journal :
        /\ journal[j].type = "ActionScheduled"
        /\ \A k \in (j + 1)..Len(journal) : journal[k].run # journal[j].run}}

\* The failures of this call: those of the step behind its last success.
SameStep(i, j) == journal[j].run = journal[i].run /\ journal[j].step = journal[i].step
ExpectedAttempt(i) ==
    1 + Cardinality({j \in 1..(i - 1) :
        /\ journal[j].type = "ActionFailed" /\ SameStep(i, j)
        /\ \A k \in j..(i - 1) : SameStep(i, k) => journal[k].type # "ActionCompleted"})

AttemptsOfACall ==
    \A key \in keys :
        LET indices == {i \in DOMAIN journal :
                         <<journal[i].run, journal[i].step>> = key /\
                         journal[i].type = "ActionScheduled"}
        IN /\ latest_attempt[key] \in 0..MaxAttempts
           /\ latest_attempt[key] = (IF indices = {} THEN 0
                 ELSE journal[CHOOSE i \in indices : \A j \in indices : j <= i].attempt)
           /\ \A i \in indices : journal[i].attempt = ExpectedAttempt(i)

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

\* Only a new call takes the counter of its step back, and never while a ticket is out.
OnlyANewCallStartsAgain ==
    [][\A key \in keys : latest_attempt'[key] < latest_attempt[key] =>
        /\ \A t \in pending : t.run # key[1]
        /\ \E action \in ActionId : journal'[Len(journal')] = Schedule(key[1], key[2], action, 1)]_vars

NewCallStartsAtAttemptOne ==
    [][\A r \in RunId, s \in StepId, a \in ActionId, n \in 1..MaxAttempts :
        ScheduleAction(r, s, a, n) => n = 1]_vars


\* RedriveCuts instantiates this slice separately from the multi-run graph.
\* Legacy is a recorded ticket, never an option offered to the new writer.
FreshCall(epoch, fence) == <<epoch, 1, fence + 1>>
WithinCall(t) == <<t[1], t[2] + 1, t[3] + 1>>
AcceptCallback(current, incoming) == current = incoming
CanApprove(epoch, binding) == epoch = binding
====
