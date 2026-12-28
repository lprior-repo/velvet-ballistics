---- MODULE TimerGenerations ----
EXTENDS Naturals, Sequences, TLC

\* The numbers that tell an old timer of a run from its present one, on one shard
\* that has room for two runs. Run 1 stays; the other place goes back and forth
\* between runs 2 and 3, by cancel and submit under the same names. A timer is armed
\* with the next number ("arm"), or by a caller that picks a number further ahead
\* ("jump"). Numbers that are gone are kept as a floor: one for the whole shard, and
\* one of its own for a run whose number was picked. There is room for two of these.
\* The path in the output is the shortest one to its state.
Runs == 1..3
Room == 2
CONSTANT Top

\* best, plain and again are history: the highest number a run ever had, how many
\* numbers were not picked, and whether a run got a number that was not a new one.
VARIABLES other, gen, own, shared, best, plain, again, path, reply
vars == <<other, gen, own, shared, best, plain, again, path, reply>>
State == <<other, gen, own, shared, best, plain, again>>

Max(a, b) == IF a > b THEN a ELSE b
Zero == [r \in Runs |-> 0]
Init == /\ other = 2 /\ gen = Zero /\ own = Zero /\ shared = 0
        /\ best = Zero /\ plain = 0 /\ again = FALSE /\ path = "" /\ reply = "-"

Floor(r) == Max(own[r], shared)
Next1(r) == Max(gen[r], Floor(r)) + 1
Owners(floors) == {r \in Runs : floors[r] > 0}

RECURSIVE Digits(_, _)
Digits(f, r) == IF r > 3 THEN "" ELSE ToString(f[r]) \o Digits(f, r + 1)
Step(op) ==
    /\ path' = (IF path = "" THEN op ELSE path \o "," \o op)
    /\ PrintT("VBROW:" \o path' \o "|" \o reply' \o "|" \o Digits(gen', 1) \o "|"
              \o Digits([r \in Runs |-> Max(gen'[r], Max(own'[r], shared')) + 1], 1))

Live == {1, other}
\* The floors after number `old` of run r is gone.
Retired(floors, r, old) == IF floors[r] > 0
                           THEN <<[floors EXCEPT ![r] = Max(@, old)], shared>>
                           ELSE <<floors, Max(shared, old)>>
Install(floors, r, number, picked) ==
    LET after == Retired(floors, r, gen[r])
        raised == IF after[1][r] > 0 \/ picked THEN Max(after[1][r], number) ELSE 0
    IN /\ gen' = [gen EXCEPT ![r] = number] /\ best' = [best EXCEPT ![r] = Max(@, number)]
       /\ again' = (again \/ number <= best[r])
       /\ own' = [after[1] EXCEPT ![r] = raised] /\ shared' = after[2]

Arm(r) == /\ r \in Live /\ Next1(r) <= Top /\ reply' = "Ok" /\ plain' = plain + 1
          /\ Install(own, r, Next1(r), FALSE) /\ UNCHANGED other /\ Step("arm" \o ToString(r))
Jump(r) ==
    /\ r \in Live /\ Next1(r) < Top /\ UNCHANGED <<other, plain>>
    /\ LET full == own[r] = 0 /\ \A s \in Runs \ {r} : own[s] > 0
           kept == IF full THEN [s \in Runs |-> IF own[s] > shared THEN own[s] ELSE 0] ELSE own
       IN IF full /\ \A s \in Runs \ {r} : kept[s] > 0
          THEN reply' = "Refused" /\ UNCHANGED <<gen, best, shared, own, again>>
          ELSE reply' = "Ok" /\ Install(kept, r, Next1(r) + 1, TRUE)
    /\ Step("jump" \o ToString(r))
Gone(r) == LET after == Retired(own, r, gen[r])
           IN gen' = [gen EXCEPT ![r] = 0] /\ own' = after[1] /\ shared' = after[2]
Drop(r) == /\ r \in Live /\ gen[r] > 0 /\ reply' = "Ok" /\ Gone(r)
           /\ UNCHANGED <<other, best, plain, again>> /\ Step("drop" \o ToString(r))
Swap == /\ reply' = "Ok" /\ Gone(other) /\ other' = 5 - other
        /\ UNCHANGED <<best, plain, again>> /\ Step("swap")
\* A shutdown drops every timer at once.
Highest == Max(IF own[1] = 0 THEN gen[1] ELSE 0, IF own[other] = 0 THEN gen[other] ELSE 0)
Clear == /\ gen # Zero /\ reply' = "Ok" /\ gen' = Zero /\ shared' = Max(shared, Highest)
         /\ UNCHANGED <<other, own, best, plain, again>> /\ Step("clear")

Next == (\E r \in Runs : Arm(r) \/ Jump(r) \/ Drop(r)) \/ Swap \/ Clear
Spec == Init /\ [][Next]_vars

TypeOK == /\ other \in 2..3 /\ gen \in [Runs -> 0..Top] /\ own \in [Runs -> 0..Top]
          /\ shared \in 0..Top /\ best \in [Runs -> 0..Top] /\ Len(path) >= 0
OnlyLiveRunsHaveTimers == \A r \in Runs : gen[r] > 0 => r \in Live
RoomIsKept == \E r \in Runs : own[r] = 0
\* A number that a run once had never comes back to it, however its timers were
\* armed, dropped or cleared and however often its name was used again.
NoNumberReturns == ~again
\* A number that one caller picked far ahead does not use up those of other runs.
PickedNumbersStayLocal == shared <= plain
====
