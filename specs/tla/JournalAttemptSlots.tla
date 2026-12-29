---- MODULE JournalAttemptSlots ----
EXTENDS Naturals, FiniteSets, TLC
CONSTANT Fault
VARIABLE slots
Runs == 1..3
Attempts == {1, 2, 65535}
Owners(s) == {r \in Runs : s[r] # 1}
Init == slots = [r \in Runs |-> 1]

\* Exclusive shard borrow: no other writer between preflight and publish.
\* Attempt is supplied by recovery, never incremented here. One erases the key.
Reserve(r) == Cardinality(Owners(slots)) < 2 \/ (r \in Owners(slots) /\ Fault # "full")
Publish(r,n) == [slots EXCEPT ![r] = IF Fault = "wrap" /\ n = 65535 THEN 1 ELSE n]
Step(r,n) ==
    LET ok == Reserve(r)
        after == IF ok THEN Publish(r,n) ELSE slots
    IN /\ slots' = after
       /\ PrintT(<<"edge", slots[1], slots[2], slots[3], r, n, IF ok THEN 1 ELSE 0,
                    after[1], after[2], after[3]>>)
       /\ Assert(ok = (Cardinality(Owners(slots) \ {r}) < 2), "reserve owner")
       /\ Assert(\A k \in Runs : after[k] = IF ok /\ k = r THEN n ELSE slots[k], "publish owner")
Next == \E r \in Runs, n \in Attempts : Step(r,n)
Bounded == slots \in [Runs -> Attempts] /\ Cardinality(Owners(slots)) <= 2
====
