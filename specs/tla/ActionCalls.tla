---- MODULE ActionCalls ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* A loop of `Passes` passes calls an action in step 1. When the call fails for good, the
\* error handler in step 2 calls the same action under the same sequence number. The run
\* may start under a release that made keys without the step and go on under this one.
CONSTANTS Passes, Attempts

VARIABLES release, status, pass, seq, step, attempt, journal, tickets, cost
vars == <<release, status, pass, seq, step, attempt, journal, tickets, cost>>

Key(form, s, q) == IF form = "old" THEN <<"old", 0, q>> ELSE <<"step", s, q>>
Last == journal[Len(journal)]
SameCall(a, b) == a.step = b.step /\ a.seq = b.seq

Text(t) == ToString(t.step) \o "." \o ToString(t.seq) \o "." \o ToString(t.attempt)
           \o (IF t.release = "old" THEN "o" ELSE "n")
KeyClass(j, i) == CHOOSE k \in 1..i : j[k].key = j[i].key
                                     /\ \A m \in 1..(k - 1) : j[m].key # j[i].key
RECURSIVE Calls(_, _), Classes(_, _)
Calls(j, i) == IF i > Len(j) THEN "" ELSE (IF i = 1 THEN "" ELSE ",") \o Text(j[i]) \o Calls(j, i + 1)
Classes(j, i) == IF i > Len(j) THEN ""
                 ELSE (IF i = 1 THEN "" ELSE ",") \o ToString(KeyClass(j, i)) \o Classes(j, i + 1)

Init == /\ release \in {"old", "new"} /\ status = "Ready"
        /\ pass = 1 /\ seq = 0 /\ step = 1 /\ attempt = 1
        /\ journal = <<>> /\ tickets = 0 /\ cost = 0

\* A retry carries the key of the attempt that failed.
Born == IF attempt > 1 THEN Last.release ELSE release
IssuedKey == IF attempt > 1 THEN Last.key ELSE Key(release, step, seq)
Counted == IF Len(journal) > 0 /\ Last.step = step /\ Last.seq = seq THEN tickets ELSE tickets + 1
Issue ==
    /\ status = "Ready"
    /\ status' = "Pending"
    /\ journal' = Append(journal, [step |-> step, seq |-> seq, attempt |-> attempt,
                                   release |-> Born, key |-> IssuedKey])
    /\ tickets' = Counted
    /\ cost' = cost + 1
    /\ UNCHANGED <<release, pass, seq, step, attempt>>
    /\ PrintT("VBROW:" \o Calls(journal', 1) \o "|" \o Classes(journal', 1) \o "|"
              \o ToString(tickets') \o "|" \o ToString(cost'))

Complete ==
    /\ status = "Pending"
    /\ status' = IF pass = Passes THEN "Finished" ELSE "Ready"
    /\ pass' = IF pass = Passes THEN pass ELSE pass + 1
    /\ seq' = seq + 1 /\ step' = 1 /\ attempt' = 1
    /\ UNCHANGED <<release, journal, tickets, cost>>
Fail ==
    /\ status = "Pending"
    /\ status' = IF attempt = Attempts /\ step = 2 THEN "Failed" ELSE "Ready"
    /\ attempt' = IF attempt < Attempts THEN attempt + 1 ELSE 1
    /\ step' = IF attempt = Attempts THEN 2 ELSE step
    /\ UNCHANGED <<release, pass, seq, journal, tickets, cost>>
Upgrade ==
    /\ release = "old" /\ status \in {"Ready", "Pending"} /\ Len(journal) > 0
    /\ release' = "new"
    /\ UNCHANGED <<status, pass, seq, step, attempt, journal, tickets, cost>>
Over == status \in {"Finished", "Failed"} /\ UNCHANGED vars
Next == Issue \/ Complete \/ Fail \/ Upgrade \/ Over
Spec == Init /\ [][Next]_vars /\ WF_vars(Issue \/ Complete \/ Fail)

TypeOK == /\ release \in {"old", "new"} /\ status \in {"Ready", "Pending", "Finished", "Failed"}
          /\ pass \in 1..Passes /\ seq \in 0..Passes /\ step \in 1..2 /\ attempt \in 1..Attempts
          /\ tickets \in Nat /\ cost \in Nat /\ Len(journal) \in 0..(2 * Passes * Attempts)
Entries == {journal[i] : i \in 1..Len(journal)}
\* What a provider sees: one key is one call, unless an older release began both calls.
OneKeyOneCall == \A a, b \in Entries :
    (a.release = "new" \/ b.release = "new") => (a.key = b.key <=> SameCall(a, b))
RetriesKeepTheirKey == \A a, b \in Entries : SameCall(a, b) => a.key = b.key
TicketsAreCalls == tickets = Cardinality({<<e.step, e.seq>> : e \in Entries})
CostIsDispatches == cost = Len(journal)
\* What admission reserved: two action steps in a loop, each with all its attempts.
WithinThePlan == tickets <= 2 * Passes /\ cost <= 2 * Passes * Attempts
Ends == <>(status \in {"Finished", "Failed"})
====
