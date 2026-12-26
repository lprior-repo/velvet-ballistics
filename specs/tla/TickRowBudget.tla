---- MODULE TickRowBudget ----
(* One drive tick adds evidence rows. A unit (one step of the drive loop, lane
   units included) adds at most Worst rows. The loop starts a unit only when
   rows + Worst <= limit, and the unit budget is limit \div Worst. The limit of
   a tick is the journal's batch room, capped by the evidence buffer. *)
EXTENDS Naturals, TLC, Sequences

CONSTANTS Cap, Worst, Work, MinRoom, Mutant
ASSUME Cap \in Nat /\ Worst \in 1..Cap /\ Work \in Nat
ASSUME MinRoom \in 0..Cap /\ Mutant \in BOOLEAN

VARIABLES limit, rows, units, remaining
vars == <<limit, rows, units, remaining>>

(* Production budget: units_within(limit, Worst). The mutant is the old fixed
   per-tick step budget, which ignores the rows. *)
Budget == IF Mutant THEN Work ELSE limit \div Worst

(* Production gate: may_start_step(rows, limit, Worst). The mutant drops it. *)
Gate == IF Mutant THEN TRUE ELSE rows + Worst <= limit

CanStart == remaining > 0 /\ Gate /\ units < Budget

Init == /\ limit \in MinRoom..Cap
        /\ rows = 0 /\ units = 0
        /\ remaining = Work

StartUnit ==
    /\ CanStart
    /\ \E k \in 1..Worst :
         /\ rows' = rows + k
         /\ PrintT("VBROW:Start|" \o ToString(limit) \o "|" \o ToString(rows)
                   \o "|" \o ToString(units) \o "|" \o ToString(rows + k))
    /\ units' = units + 1
    /\ remaining' = remaining - 1
    /\ UNCHANGED limit

(* The tick ends when no unit can start. The next tick takes its room afresh. *)
EndTick ==
    /\ remaining > 0
    /\ ~CanStart
    /\ \E newLimit \in MinRoom..Cap :
         /\ limit' = newLimit
         /\ PrintT("VBROW:End|" \o ToString(limit) \o "|" \o ToString(rows)
                   \o "|" \o ToString(units) \o "|" \o ToString(newLimit))
    /\ rows' = 0 /\ units' = 0
    /\ UNCHANGED remaining

Next == StartUnit \/ EndTick \/ (remaining = 0 /\ UNCHANGED vars)

Spec == Init /\ [][Next]_vars /\ WF_vars(StartUnit) /\ WF_vars(EndTick)

TypeOK == /\ limit \in 0..Cap /\ rows \in 0..(Cap + Worst)
          /\ units \in 0..Work /\ remaining \in 0..Work

(* Safety: a tick never holds more rows than its limit, and its units fit the budget. *)
RowsWithinLimit == rows <= limit
UnitsWithinBudget == units * Worst <= limit \/ Mutant

(* Liveness: under a room of at least one unit, every finite run finishes. *)
Finishes == (remaining > 0) ~> (remaining = 0)
====
