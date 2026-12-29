---- MODULE QueryBounds ----
EXTENDS Naturals, Sequences

CONSTANTS MaxSetAside, MaxOutcomes, MaxTrace
ASSUME MaxSetAside \in Nat /\ MaxOutcomes \in Nat /\ MaxTrace \in Nat

VARIABLES setAside, outcomes, dropped
vars == <<setAside, outcomes, dropped>>

TypeOK ==
    /\ setAside \in Seq([run: Nat, reason: STRING])
    /\ outcomes \in Seq([run: Nat, ticket: Nat, result: STRING])
    /\ dropped \in Nat
    /\ Len(setAside) <= MaxSetAside
    /\ Len(outcomes) <= MaxOutcomes
    /\ dropped <= MaxTrace

Init == /\ setAside = <<>> /\ outcomes = <<>> /\ dropped = 0

AppendBounded(seq, item, bound) ==
    IF bound = 0 THEN <<>>
    ELSE IF Len(seq) < bound THEN Append(seq, item)
    ELSE Tail(seq) \o <<item>>

RecordSetAside(run, reason) ==
    /\ setAside' = AppendBounded(setAside, [run |-> run, reason |-> reason], MaxSetAside)
    /\ UNCHANGED <<outcomes, dropped>>

RecordOutcome(run, ticket, result) ==
    /\ outcomes' = AppendBounded(outcomes, [run |-> run, ticket |-> ticket, result |-> result], MaxOutcomes)
    /\ UNCHANGED <<setAside, dropped>>

DropTrace ==
    /\ dropped < MaxTrace
    /\ dropped' = dropped + 1
    /\ UNCHANGED <<setAside, outcomes>>

Next == RecordSetAside(0, "startup") \/ RecordOutcome(0, 0, "queued") \/ DropTrace

Bounded == []TypeOK

Spec == Init /\ [][Next]_vars
THEOREM Spec => Bounded

====
