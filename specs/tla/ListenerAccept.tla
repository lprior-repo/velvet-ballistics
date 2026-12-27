---- MODULE ListenerAccept ----
EXTENDS Naturals, Sequences, TLC

(* Readiness is edge-triggered: the operating system announces new connections
   once. A connection the server did not take in that turn, because a call
   failed or because the turn used up its calls, stays queued with no further
   announcement, so the server has to come back for it by itself. *)
CONSTANTS Clients, Faults, Budget
VARIABLES waiting, taken, edge, rest, left, descriptors, broken, serving, faults, answer
vars == <<waiting, taken, edge, rest, left, descriptors, broken, serving, faults, answer>>

(* The decision of the server after one answer. `last` means no call is left. *)
After(o, last) ==
    CASE o \in {"Accepted", "Interrupted"} -> IF last THEN "Soon" ELSE "Continue"
      [] o = "WouldBlock" -> "Listen"
      [] o = "Failed" -> "Later"
      [] o = "Broken" -> "Stop"

Init == /\ waiting = 0 /\ taken = 0 /\ edge = FALSE /\ rest = "Listen" /\ left = 0
        /\ descriptors \in BOOLEAN /\ broken = FALSE /\ serving = TRUE /\ faults = 0
        /\ answer = "None"

Connect == /\ waiting + taken < Clients /\ waiting' = waiting + 1 /\ edge' = TRUE
           /\ UNCHANGED <<taken, rest, left, descriptors, broken, serving, faults, answer>>
(* Starvation, interruption and breakage are finite; nothing can serve through
   an operating system that refuses forever. *)
Starve == /\ faults < Faults /\ faults' = faults + 1 /\ descriptors /\ descriptors' = FALSE
          /\ UNCHANGED <<waiting, taken, edge, rest, left, broken, serving, answer>>
Free == /\ ~descriptors /\ descriptors' = TRUE
        /\ UNCHANGED <<waiting, taken, edge, rest, left, broken, serving, faults, answer>>
Break == /\ faults < Faults /\ faults' = faults + 1 /\ ~broken /\ broken' = TRUE
         /\ UNCHANGED <<waiting, taken, edge, rest, left, descriptors, serving, answer>>
Wake == /\ serving /\ left = 0 /\ (edge \/ rest \in {"Soon", "Later"})
        /\ left' = Budget /\ rest' = "Continue" /\ edge' = FALSE
        /\ UNCHANGED <<waiting, taken, descriptors, broken, serving, faults, answer>>

Possible(o) == CASE o = "Broken" -> broken
                 [] o = "Interrupted" -> ~broken /\ faults < Faults
                 [] o = "Accepted" -> ~broken /\ waiting > 0 /\ descriptors
                 [] o = "Failed" -> ~broken /\ waiting > 0 /\ ~descriptors
                 [] o = "WouldBlock" -> ~broken /\ waiting = 0
Accept(o) ==
    LET step == After(o, left = 1) IN
    /\ serving /\ left > 0 /\ Possible(o)
    /\ waiting' = IF o = "Accepted" THEN waiting - 1 ELSE waiting
    /\ taken' = IF o = "Accepted" THEN taken + 1 ELSE taken
    /\ rest' = step /\ left' = IF step = "Continue" THEN left - 1 ELSE 0
    /\ serving' = (step # "Stop") /\ answer' = o
    /\ faults' = IF o = "Interrupted" THEN faults + 1 ELSE faults
    /\ PrintT("VBROW:" \o o \o "|" \o (IF left = 1 THEN "1" ELSE "0") \o "|" \o step)
    /\ UNCHANGED <<edge, descriptors, broken>>

Outcomes == {"Accepted", "WouldBlock", "Interrupted", "Failed", "Broken"}
Next == \/ Connect \/ Starve \/ Free \/ Break \/ Wake \/ (\E o \in Outcomes : Accept(o))
        \/ UNCHANGED vars
Spec == /\ Init /\ [][Next]_vars /\ WF_vars(Wake) /\ WF_vars(Free)
        /\ WF_vars(\E o \in Outcomes : Accept(o))

TypeOK == /\ waiting \in 0..Clients /\ taken \in 0..Clients /\ waiting + taken <= Clients
          /\ faults \in 0..Faults /\ left \in 0..Budget /\ answer \in Outcomes \cup {"None"}
          /\ rest \in {"Continue", "Listen", "Soon", "Later", "Stop"}
          /\ {edge, descriptors, broken, serving} \subseteq BOOLEAN
(* Between turns the server may rely on the next announcement only when it has
   seen the line empty, or that announcement is already there. *)
NothingForgotten == waiting > 0 /\ serving /\ left = 0 /\ ~edge => rest \in {"Soon", "Later"}
(* One client, one fault or one busy moment never ends the service. *)
StopsOnlyWhenBroken == serving \/ broken
(* Without a free descriptor the server waits its normal time, it does not spin. *)
WaitsWhileRefused == answer = "Failed" /\ left = 0 => rest # "Soon"
Served == (waiting > 0) ~> (waiting = 0 \/ ~serving)
====
