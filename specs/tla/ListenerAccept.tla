---- MODULE ListenerAccept ----
EXTENDS Naturals, Sequences, TLC

(* Readiness is edge-triggered: the operating system announces new connections
   once. A connection that could not be taken (no free descriptor, interrupted
   call) stays queued with no further announcement, so the server has to come
   back for it by itself. *)
CONSTANTS Clients, Faults
VARIABLES waiting, taken, edge, deferred, descriptors, serving, turn, faults
vars == <<waiting, taken, edge, deferred, descriptors, serving, turn, faults>>

Step(o) == CASE o = "Accepted" -> "Admit" [] o = "WouldBlock" -> "Idle"
             [] o = "Interrupted" -> "Again" [] o = "Failed" -> "Defer" [] o = "Broken" -> "Stop"

Init == /\ waiting = 0 /\ taken = 0 /\ edge = FALSE /\ deferred = FALSE
        /\ descriptors \in BOOLEAN /\ serving = TRUE /\ turn = FALSE /\ faults = 0

Connect == /\ waiting + taken < Clients /\ waiting' = waiting + 1 /\ edge' = TRUE
           /\ UNCHANGED <<taken, deferred, descriptors, serving, turn, faults>>
(* Starvation and interruption are finite; nothing can serve through an
   operating system that refuses forever. *)
Starve == /\ faults < Faults /\ faults' = faults + 1 /\ descriptors /\ descriptors' = FALSE
          /\ UNCHANGED <<waiting, taken, edge, deferred, serving, turn>>
Free == /\ ~descriptors /\ descriptors' = TRUE
        /\ UNCHANGED <<waiting, taken, edge, deferred, serving, turn, faults>>
Wake == /\ serving /\ ~turn /\ (edge \/ deferred) /\ turn' = TRUE /\ edge' = FALSE /\ deferred' = FALSE
        /\ UNCHANGED <<waiting, taken, descriptors, serving, faults>>

Possible(o) == CASE o = "Accepted" -> waiting > 0 /\ descriptors
                 [] o = "WouldBlock" -> waiting = 0
                 [] o = "Failed" -> waiting > 0 /\ ~descriptors
                 [] o = "Interrupted" -> faults < Faults
                 [] OTHER -> TRUE
Accept(o) ==
    LET step == Step(o) IN
    /\ serving /\ turn /\ Possible(o)
    /\ waiting' = IF step = "Admit" THEN waiting - 1 ELSE waiting
    /\ taken' = IF step = "Admit" THEN taken + 1 ELSE taken
    /\ deferred' = (step = "Defer") /\ turn' = (step \in {"Admit", "Again"})
    /\ serving' = (step # "Stop")
    /\ faults' = IF o = "Interrupted" THEN faults + 1 ELSE faults
    /\ PrintT("VBROW:" \o o \o "|" \o step) /\ UNCHANGED <<edge, descriptors>>

Outcomes == {"Accepted", "WouldBlock", "Interrupted", "Failed", "Broken"}
Next == Connect \/ Starve \/ Free \/ Wake \/ (\E o \in Outcomes : Accept(o)) \/ UNCHANGED vars
Spec == /\ Init /\ [][Next]_vars /\ WF_vars(Wake) /\ WF_vars(Free)
        /\ WF_vars(Accept("Accepted") \/ Accept("WouldBlock") \/ Accept("Failed"))

TypeOK == /\ waiting \in 0..Clients /\ taken \in 0..Clients /\ waiting + taken <= Clients /\ faults \in 0..Faults
          /\ {edge, deferred, descriptors, serving, turn} \subseteq BOOLEAN
(* A waiting client always has something that will bring the server back. *)
NothingForgotten == waiting > 0 /\ serving => edge \/ deferred \/ turn
Served == (waiting > 0) ~> (waiting = 0 \/ ~serving)
====
