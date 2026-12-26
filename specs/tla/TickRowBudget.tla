---- MODULE TickRowBudget ----
(* One drive tick writes one journal batch: the evidence rows of its units, then
   at most Trailer rows (the resolved retry timer, the failed attempt, the next
   ticket or schedule row, its deadline, or the terminal row). A unit is one step
   of the drive loop, lane units included, and adds at most Worst rows. The
   journal has room for a number of rows that differs from tick to tick, because
   other runs write to the same queue. *)
EXTENDS Naturals, TLC, Sequences

CONSTANTS Cap, Worst, Trailer, MaxRoom, Work
ASSUME Cap \in Nat /\ Worst \in 1..Cap /\ Trailer \in Nat /\ Work \in Nat
ASSUME MaxRoom >= Worst + Trailer

VARIABLES room, rows, units, remaining, batch
vars == <<room, rows, units, remaining, batch>>

Min(a, b) == IF a <= b THEN a ELSE b

(* Production: tick_row_limit(capacity, room, TRAILER_ROWS). *)
Limit == IF room < Trailer THEN 0 ELSE Min(room - Trailer, Cap)

(* Production: units_within(limit, ROWS_PER_UNIT) and may_start_step. *)
CanStart == /\ remaining > 0
            /\ rows + Worst <= Limit
            /\ units < Limit \div Worst

Init == room \in 0..MaxRoom /\ rows = 0 /\ units = 0 /\ remaining = Work /\ batch = 0

Row(kind, after) ==
    PrintT("VBROW:" \o kind \o "|" \o ToString(room) \o "|" \o ToString(rows)
           \o "|" \o ToString(units) \o "|" \o ToString(after))

StartUnit ==
    /\ CanStart
    /\ \E k \in 1..Worst : rows' = rows + k /\ Row("Start", rows + k)
    /\ units' = units + 1
    /\ remaining' = remaining - 1
    /\ UNCHANGED <<room, batch>>

(* A tick that started nothing writes nothing and keeps the run ready. *)
EndTick ==
    /\ remaining > 0 \/ rows > 0
    /\ ~CanStart
    /\ Row("End", remaining)
    /\ batch' \in (IF units = 0 THEN {0} ELSE rows..(rows + Trailer))
    /\ rows' = 0 /\ units' = 0
    /\ UNCHANGED <<room, remaining>>

(* The queue is written out and other runs fill it again. *)
NextTick ==
    /\ rows = 0 /\ units = 0
    /\ room' \in 0..MaxRoom
    /\ batch' = 0
    /\ UNCHANGED <<rows, units, remaining>>

Next == StartUnit \/ EndTick \/ NextTick
Spec == Init /\ [][Next]_vars /\ WF_vars(StartUnit) /\ WF_vars(EndTick)

TypeOK == /\ room \in 0..MaxRoom /\ units \in 0..Work /\ remaining \in 0..Work
          /\ rows \in Nat /\ batch \in Nat

(* The journal never refuses a batch for want of room, and the evidence buffer
   never overflows. Neither names the gate. *)
BatchFits == batch <= room
BufferFits == rows <= Cap

(* Once every tick has room for one unit and its trailer, the run ends. *)
Finishes == <>[](room >= Worst + Trailer) => <>(remaining = 0 /\ rows = 0)
====
