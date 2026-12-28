---- MODULE CompletionWatermark ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

\* Completions of one run arrive in any order and are handed on in theirs. The
\* watermark is the last one handed on; later ones wait in a bounded table, and
\* a waiter for a number is released when the watermark reaches it.
Numbers == 1..4
MaxPending == 2
MaxWaiters == 1

VARIABLES boundary, pending, waiters, reported, drained
vars == <<boundary, pending, waiters, reported, drained>>

Init == /\ boundary = 0 /\ pending = {} /\ waiters = {} /\ reported = {} /\ drained = <<>>

Digits(numbers) == (IF 1 \in numbers THEN "1" ELSE "") \o (IF 2 \in numbers THEN "2" ELSE "")
                   \o (IF 3 \in numbers THEN "3" ELSE "") \o (IF 4 \in numbers THEN "4" ELSE "")
Shape(b, p, w) == ToString(b) \o ":" \o Digits(p) \o ":" \o Digits(w)
Step(op, reply) == PrintT("VBROW:" \o Shape(boundary, pending, waiters) \o "|" \o op \o "|" \o reply
                          \o "|" \o Shape(boundary', pending', waiters'))
Refused(op, why) == UNCHANGED <<boundary, pending, waiters, reported, drained>> /\ Step(op, why)

\* The last number up to which nothing is missing.
Reach(numbers) == CHOOSE n \in boundary..4 :
                      /\ (boundary + 1)..n \subseteq numbers /\ (n + 1) \notin numbers
Complete(n) ==
    LET op == "done" \o ToString(n) IN
    IF n <= boundary \/ n \in pending THEN Refused(op, "Duplicate")
    ELSE IF n # boundary + 1 /\ Cardinality(pending) = MaxPending THEN Refused(op, "Full")
    ELSE LET next == Reach(pending \cup {n}) IN
         /\ boundary' = next /\ pending' = {m \in pending \cup {n} : m > next}
         /\ waiters' = {w \in waiters : w > next} /\ reported' = reported \cup {n}
         /\ drained' = drained \o [i \in 1..(next - boundary) |-> boundary + i]
         /\ Step(op, "Ok:" \o Digits((boundary + 1)..next))
Wait(n) ==
    LET op == "wait" \o ToString(n) IN
    IF n <= boundary \/ n \in waiters THEN Refused(op, "Ok:")
    ELSE IF Cardinality(waiters) = MaxWaiters THEN Refused(op, "Full")
    ELSE waiters' = waiters \cup {n} /\ UNCHANGED <<boundary, pending, reported, drained>> /\ Step(op, "Ok:")
Next == \E n \in Numbers : Complete(n) \/ (n \in 2..3 /\ Wait(n))
        \/ Refused("other1", "WrongRun") \/ Refused("done0", "Invalid")
Spec == Init /\ [][Next]_vars

TypeOK == /\ boundary \in 0..4 /\ Cardinality(pending) <= MaxPending /\ Cardinality(waiters) <= MaxWaiters
\* Told from what was reported: nothing is handed on early, late, twice or never.
HandedOnInOrder == drained = [i \in 1..boundary |-> i]
NothingEarly == \A n \in 1..boundary : n \in reported
NothingLate == (boundary + 1) \notin reported
NothingLost == \A n \in reported : n <= boundary \/ n \in pending
WaitersAreReleased == \A w \in waiters : w > boundary
====
