---- MODULE DeliverySettlement ----
EXTENDS Naturals, Sequences, TLC

(* A socket client is told "accepted" before its command runs. The run can
   finish, be retired or never have existed by the time the command is
   delivered. Dropping the command is safe only when it wrote nothing. *)
VARIABLES run, queue, journal, dropped, serving, requests, last, wrote
vars == <<run, queue, journal, dropped, serving, requests, last, wrote>>

Max == 2
Known == run # "Unknown" \/ queue > 0
Settle(failed, refusal, before, after) ==
    IF ~failed THEN "Applied" ELSE IF refusal /\ before = after THEN "Refused" ELSE "Stop"

Init == /\ run \in {"Unknown", "Live"} /\ queue = 0 /\ journal = 0 /\ dropped = 0
        /\ serving = TRUE /\ requests = 0 /\ last = "None" /\ wrote = 0

Request ==
    /\ serving /\ requests < Max /\ requests' = requests + 1
    /\ queue' = IF Known THEN queue + 1 ELSE queue
    /\ PrintT("VBROW:Request|" \o run \o "|" \o ToString(queue) \o "|"
              \o (IF Known THEN "Accepted" ELSE "RunNotFound") \o "|" \o ToString(queue'))
    /\ last' = "None" /\ wrote' = 0 /\ UNCHANGED <<run, journal, dropped, serving>>

(* The engine completes the run by itself, then forgets it to bound memory. *)
Finish == /\ serving /\ run = "Live" /\ run' = "Retained" /\ journal' = journal + 1
          /\ last' = "None" /\ wrote' = 0 /\ UNCHANGED <<queue, dropped, serving, requests>>
Retire == /\ serving /\ run = "Retained" /\ run' = "Unknown"
          /\ last' = "None" /\ wrote' = 0 /\ UNCHANGED <<queue, journal, dropped, serving, requests>>

(* Sound: the command runs. Fault: the journal refuses it before writing.
   Torn: a row lands and the command is refused afterwards. *)
Modes == {"Sound", "Fault", "Torn"}
Deliver(mode) ==
    LET refusal == run = "Unknown" \/ mode = "Torn"
        failed == refusal \/ mode = "Fault"
        rows == IF run = "Live" /\ mode # "Fault" THEN 1 ELSE 0
        out == Settle(failed, refusal, journal, journal + rows)
    IN /\ serving /\ queue > 0 /\ queue' = queue - 1
       /\ (mode # "Sound" => run = "Live")
       /\ journal' = journal + rows /\ wrote' = rows
       /\ run' = IF rows = 1 THEN "Retained" ELSE run
       /\ dropped' = IF out = "Refused" THEN dropped + 1 ELSE dropped
       /\ serving' = (out # "Stop") /\ last' = out
       /\ PrintT("VBROW:Deliver|" \o run \o "|" \o mode \o "|" \o out \o "|" \o run' \o "|" \o ToString(rows))
       /\ UNCHANGED requests

Next == Request \/ Finish \/ Retire \/ (\E mode \in Modes : Deliver(mode)) \/ UNCHANGED vars
Spec == Init /\ [][Next]_vars /\ WF_vars(\E mode \in Modes : Deliver(mode))

TypeOK == /\ run \in {"Unknown", "Live", "Retained"} /\ queue \in 0..Max /\ journal \in 0..1
          /\ dropped \in 0..Max /\ requests \in 0..Max /\ wrote \in 0..1
          /\ last \in {"None", "Applied", "Refused", "Stop"}
DropWroteNothing == last = "Refused" => wrote = 0 /\ serving
(* No client command alone can stop the server: it takes a fault on a live run. *)
OnlyFaultStops == ~serving => last = "Stop" /\ (run = "Live" \/ wrote = 1)
FinishedRunsHaveARow == run = "Retained" => journal = 1
QueueDrains == (queue > 0) ~> (queue = 0 \/ ~serving)
====
