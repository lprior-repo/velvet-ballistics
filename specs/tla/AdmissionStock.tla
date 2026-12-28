---- MODULE AdmissionStock ----
EXTENDS Naturals, Sequences, TLC
\* Independent in-memory cuts, no journal writes. A peer run remains indexed.
\* Pool capacity two (below idle eviction); n is available, cache allocated.
\* For the two indexes n counts entries for the selected run only.
VARIABLES op, n, cache, done, left, idle
vars == <<op, n, cache, done, left, idle>>
Pool == {"Take", "Release", "WrongShape"}
Init == /\ op \in Pool \cup {"CheckOut", "CheckIn", "Dequeue"}
        /\ n \in 0..2 /\ cache \in 0..n
        /\ (op \notin Pool => cache = 0)
        /\ (op = "CheckOut" => n = 0)
        /\ (op = "CheckIn" => n <= 1)
        /\ done = FALSE /\ left = n /\ idle = cache
Take == /\ op = "Take" /\ n > 0
        /\ left' = n - 1 /\ idle' = IF cache > 0 THEN cache - 1 ELSE 0
Release == /\ op = "Release" /\ n < 2
           /\ left' = n + 1 /\ idle' = cache + 1
CheckOut == /\ op = "CheckOut" /\ left' = 1 /\ UNCHANGED idle
CheckIn == /\ op = "CheckIn" /\ left' = 0 /\ UNCHANGED idle
Dequeue == /\ op = "Dequeue" /\ n > 0 /\ left' = n - 1 /\ UNCHANGED idle
Refuse == /\ (op = "WrongShape" \/ (op = "Release" /\ n = 2) \/ (op \in {"Take", "Dequeue"} /\ n = 0))
          /\ UNCHANGED <<left, idle>>
Field(x) == "|" \o ToString(x)
Next == \/ /\ ~done /\ done' = TRUE /\ UNCHANGED <<op, n, cache>>
           /\ (Take \/ Release \/ CheckOut \/ CheckIn \/ Dequeue \/ Refuse)
           /\ PrintT("VBROW:" \o op \o Field(n) \o Field(cache) \o Field(left') \o Field(idle'))
        \/ (done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == left \in 0..2 /\ idle \in 0..2 /\ done \in BOOLEAN
Stock == (done /\ op \in Pool) =>
           CASE op = "Take" /\ n > 0 -> left + 1 = n /\ idle + (IF cache = 0 THEN 0 ELSE 1) = cache
             [] op = "Release" /\ n < 2 -> left = n + 1 /\ idle = cache + 1
             [] OTHER -> left = n /\ idle = cache
Ownership == (done /\ op \in {"CheckOut", "CheckIn"}) => left = (IF op = "CheckOut" THEN 1 ELSE 0)
Counts == (done /\ op = "Dequeue") => left + (IF n = 0 THEN 0 ELSE 1) = n
====
