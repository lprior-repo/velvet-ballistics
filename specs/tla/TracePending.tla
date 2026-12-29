---- MODULE TracePending ----
EXTENDS Naturals, Sequences, TLC

\* Pending trace of capacity three. Event IDs are their original positions.
\* T is the requested run, P is a peer. Restoration uses the same producer
\* after draining it, so no competing push or allocation failure is modeled.
VARIABLES owners, limit, queue, kept, taken, done
vars == <<owners, limit, queue, kept, taken, done>>
Original == [i \in DOMAIN owners |-> i]
Init == /\ owners \in UNION {[1..n -> {"T", "P"}] : n \in 0..3}
        /\ limit \in {0, 1, 2, 4}
        /\ queue = Original /\ kept = <<>> /\ taken = <<>> /\ done = FALSE

Scan == /\ ~done /\ limit > 0 /\ queue # <<>>
        /\ queue' = Tail(queue)
        /\ LET i == Head(queue) IN
           IF owners[i] = "T" /\ Len(taken) < limit
           THEN /\ taken' = Append(taken, i) /\ UNCHANGED kept
           ELSE /\ kept' = Append(kept, i) /\ UNCHANGED taken
        /\ UNCHANGED <<owners, limit, done>>
Restore == /\ ~done /\ (queue = <<>> \/ limit = 0)
           /\ done' = TRUE /\ queue' = kept \o queue /\ kept' = <<>>
           /\ UNCHANGED <<owners, limit, taken>>

RECURSIVE Text(_)
Text(s) == IF s = <<>> THEN "" ELSE Head(s) \o Text(Tail(s))
Ids(s) == Text([i \in DOMAIN s |-> ToString(s[i])])
Emit == /\ done /\ UNCHANGED vars
        /\ PrintT("VBROW:" \o Text(owners) \o "|" \o ToString(limit) \o "|"
                  \o Ids(taken) \o "|" \o Ids(queue))
Next == Scan \/ Restore \/ Emit

\* Independent oracle: partition original positions by rank among target events.
Matches == SelectSeq(Original, LAMBDA i: owners[i] = "T")
Expected == SubSeq(Matches, 1, IF limit < Len(Matches) THEN limit ELSE Len(Matches))
Selection == done => taken = Expected
StableFIFO == done => queue = SelectSeq(Original, LAMBDA i: \A j \in DOMAIN Expected : Expected[j] # i)
====
