---- MODULE DriveCommit ----
EXTENDS Naturals, Sequences, FiniteSets, TLC

(* One tick drives a run until it stops, and everything the tick did becomes one
   batch: evidence (E), the deadline (L) and schedule of a wait (W) or an ask (Q),
   the ticket of an action (A), which is where an effect outside begins,
   the end of the run (R finished, F failed) and the retry checkpoint (K). The
   shard changes its memory only after the journal took and synced the batch:
   `safe` holds the rows that a sync covered, and a crash takes the others. A batch over
   the byte budget is replaced by the failure of the run. A crash loses the
   memory, and recovery reads the run back from the rows alone. The same rows
   can also reach the reader damaged. *)

VARIABLES stop, budget, io, rows, safe, up, place, timer, question, ticket, quota, damage, verdict
memory == <<place, timer, question, ticket, quota>>
reader == <<damage, verdict>>
vars == <<stop, budget, io, rows, safe, up, memory, reader>>

(* "spent" ran out of its transitions before it took a step, so it has no evidence. *)
Stops == {"continue", "action", "wait", "ask", "openask", "finish", "spent"}
(* A run that already took its last step has no step left that a retry could take. *)
Failure(s) == IF s = "finish" THEN <<"F">> ELSE <<"F", "K">>
Batch(s, b) == IF b = "over" THEN Failure(s)
               ELSE CASE s = "continue" -> <<"E">> [] s = "wait" -> <<"E", "L", "W">>
                      [] s = "action" -> <<"E", "A">>
                      [] s = "ask" -> <<"E", "L", "Q">> [] s = "openask" -> <<"E", "Q">>
                      [] s = "finish" -> <<"E", "R">> [] OTHER -> Failure(s)

Among(r, codes) == \E i \in DOMAIN r : r[i] \in codes
RECURSIVE Text(_)
Text(codes) == IF codes = <<>> THEN "" ELSE Head(codes) \o Text(Tail(codes))
Flag(b, code) == IF b THEN code ELSE "-"

Init == /\ stop \in Stops /\ budget \in {"fits", "over"} /\ io \in {"accept", "refuse"}
        /\ rows = <<>> /\ safe = <<>> /\ up = TRUE
        /\ place = "ready" /\ timer = FALSE /\ question = FALSE /\ ticket = FALSE /\ quota = TRUE
        /\ damage = "none" /\ verdict = "none"

(* What the shard holds for a run with these rows. *)
Placed(r) == IF Among(r, {"R", "F"}) THEN "gone"
             ELSE IF Among(r, {"W", "Q", "A"}) THEN "parked" ELSE "ready"
Hold(r) == /\ place' = Placed(r) /\ timer' = Among(r, {"L"}) /\ ticket' = Among(r, {"A"})
           /\ question' = Among(r, {"Q"}) /\ quota' = (Placed(r) # "gone")
Held == place' \o "|" \o Flag(timer', "T") \o Flag(question', "Q") \o Flag(ticket', "A") \o Flag(quota', "$")
Row(result) == PrintT("VBROW:drive|" \o stop \o "|" \o budget \o "|" \o result \o "|"
                      \o Text(Batch(stop, budget)) \o "|" \o Text(rows') \o "|" \o Held)

Drive == /\ up /\ place = "ready" /\ rows = <<>> /\ io = "accept"
         /\ rows' = Batch(stop, budget) /\ safe' = rows' /\ Hold(rows') /\ Row("Ok")
         /\ UNCHANGED <<stop, budget, io, up, reader>>
(* The fault is over when the drive is offered again. *)
Refuse == /\ up /\ place = "ready" /\ rows = <<>> /\ io = "refuse" /\ io' = "accept"
          /\ UNCHANGED <<stop, budget, rows, safe, up, memory, reader>> /\ Row("Refused")
Crash == /\ up /\ damage = "none" /\ up' = FALSE /\ rows' = safe
         /\ place' = "gone" /\ timer' = FALSE /\ question' = FALSE /\ ticket' = FALSE /\ quota' = FALSE
         /\ UNCHANGED <<stop, budget, io, safe, reader>>
Recover == /\ ~up /\ up' = TRUE /\ Hold(rows)
           /\ UNCHANGED <<stop, budget, io, rows, safe, reader>>
           /\ PrintT("VBROW:recover|" \o stop \o "|" \o budget \o "|" \o Text(rows) \o "|" \o Held)

(* A finished history as a strict reader may find it (S: the end names another slot). *)
Damaged == [whole |-> <<"E", "R">>, cut |-> <<"E">>, twice |-> <<"E", "R", "R">>,
            slot |-> <<"E", "S">>, early |-> <<"R", "E">>]
Accepts(r) == /\ Len(r) > 1 /\ r[Len(r)] = "R"
              /\ \A i \in 1..(Len(r) - 1) : r[i] = "E"
Read == /\ up /\ damage = "none" /\ Among(rows, {"R"})
        /\ damage' \in DOMAIN Damaged
        /\ verdict' = (IF Accepts(Damaged[damage']) THEN "Read" ELSE "Damaged")
        /\ UNCHANGED <<stop, budget, io, rows, safe, up, memory>>
        /\ PrintT("VBROW:read|" \o damage' \o "|" \o verdict')

Next == Drive \/ Refuse \/ Crash \/ Recover \/ Read \/ (rows # <<>> /\ up /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ SF_vars(Drive \/ Refuse) /\ WF_vars(Recover)

TypeOK == /\ stop \in Stops /\ budget \in {"fits", "over"} /\ io \in {"accept", "refuse"}
          /\ up \in BOOLEAN /\ place \in {"ready", "parked", "gone"}
          /\ timer \in BOOLEAN /\ question \in BOOLEAN /\ ticket \in BOOLEAN /\ quota \in BOOLEAN

(* A timer, a question or a ticket that anybody outside can see is one that a
   restart would find, also after a power loss. *)
SuspensionIsWritten == /\ (timer => Among(safe, {"L"})) /\ (question => Among(safe, {"Q"}))
                       /\ (ticket => Among(safe, {"A"})) /\ (place = "parked" => Among(safe, {"W", "Q", "A"}))
(* No end is counted and no quota is given back for a run that a power loss brings back. *)
AnsweredIsSynced == safe = rows
(* A run ends at most once, and nothing follows its end but the checkpoint. *)
EndsOnce == /\ Cardinality({i \in DOMAIN rows : rows[i] \in {"R", "F"}}) <= 1
            /\ \A i \in DOMAIN rows : rows[i] = "R" => i = Len(rows)
(* Only the failure itself may pass a spent byte budget. *)
BudgetHolds == budget = "over" => \A i \in DOMAIN rows : rows[i] \in {"F", "K"}
(* The quota is held for as long as the run can go on, and not a moment longer. *)
QuotaFollowsTheEnd == up => (quota <=> ~Among(rows, {"R", "F"}))
RefusalChangesNothing == [][Refuse => UNCHANGED <<rows, memory>>]_vars
(* The reader takes exactly the finished history that a drive can write. *)
ReadsWhatWasWritten == verdict = "Read" <=> damage = "whole"
Settles == <>(rows # <<>>)
====
