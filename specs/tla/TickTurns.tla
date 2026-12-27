---- MODULE TickTurns ----
EXTENDS Naturals, Sequences, TLC

(* One shard tick serves one piece of work: a queued command, a due timer or a
   ready run. Work arrives whenever it likes, so a client that never pauses, a
   timer that is always due and a run that is always ready are all behaviours.
   Commands go before timers and timers before runs, until a timer or a run has
   given way Patience ticks in a row. *)
CONSTANT Patience

Classes == {"Command", "Timer", "Run"}
VARIABLES waiting, gave, served
vars == <<waiting, gave, served>>

Turn == IF waiting["Run"] = 1 /\ gave["Run"] >= Patience THEN "Run"
        ELSE IF waiting["Timer"] = 1 /\ gave["Timer"] >= Patience THEN "Timer"
        ELSE IF waiting["Command"] = 1 THEN "Command"
        ELSE IF waiting["Timer"] = 1 THEN "Timer"
        ELSE IF waiting["Run"] = 1 THEN "Run" ELSE "None"

Init == /\ waiting \in [Classes -> 0..1] /\ served = "None"
        /\ gave = [c \in Classes |-> 0]

Arrive(c) == /\ waiting[c] = 0 /\ waiting' = [waiting EXCEPT ![c] = 1]
             /\ UNCHANGED <<gave, served>>

Cap == Patience + 3
State(w, g) == ToString(g["Timer"]) \o "|" \o ToString(g["Run"]) \o "|" \o ToString(w["Command"])
               \o "|" \o ToString(w["Timer"]) \o "|" \o ToString(w["Run"])
Tick ==
    /\ served' = Turn
    /\ waiting' = IF Turn = "None" THEN waiting ELSE [waiting EXCEPT ![Turn] = 0]
    /\ gave' = [c \in Classes |->
                  IF c = Turn \/ waiting[c] = 0 THEN 0
                  ELSE IF gave[c] = Cap THEN Cap ELSE gave[c] + 1]
    /\ PrintT("VBROW:" \o State(waiting, gave) \o "|" \o Turn \o "|" \o State(waiting', gave'))

Next == Tick \/ (\E c \in Classes : Arrive(c))
Spec == Init /\ [][Next]_vars /\ WF_vars(Tick)

TypeOK == /\ waiting \in [Classes -> 0..1] /\ gave \in [Classes -> 0..Cap]
          /\ served \in Classes \cup {"None"}
(* How many ticks in a row each kind of waiting work can be passed over. *)
GiveWayBound == gave["Command"] <= 2 /\ gave["Timer"] <= Patience + 1 /\ gave["Run"] <= Patience
(* A tick is idle only when there was nothing to do. *)
WorkConserving == [][Tick /\ served' = "None" => \A c \in Classes : waiting[c] = 0]_vars
NoClassStarves == \A c \in Classes : (waiting[c] = 1) ~> (waiting[c] = 0)
====
