---- MODULE DeliverySettlement ----
EXTENDS Naturals, Sequences, TLC

(* A socket client is told "accepted" before its command runs. The run can
   finish, be retired or never have existed by the time the command is
   delivered. Dropping the command is safe only when it wrote nothing, or when
   what it wrote is the complete end of the run. *)
VARIABLES run, queue, journal, dropped, serving, requests, last, wrote
vars == <<run, queue, journal, dropped, serving, requests, last, wrote>>

Max == 2
Settle(failed, refusal, before, after, ended) ==
    IF ~failed THEN "Applied"
    ELSE IF refusal /\ before = after THEN "Refused"
    ELSE IF refusal /\ ended THEN "RunEnded" ELSE "Stop"

Init == /\ run \in {"Unknown", "Starting", "Live"} /\ queue = 0 /\ journal = 0 /\ dropped = 0
        /\ serving = TRUE /\ requests = 0 /\ last = "None" /\ wrote = 0

(* A cancel is queued for a run it can still stop. A finished run needs nothing
   and an unknown one is refused, however many commands are queued for either. *)
Stoppable == run \in {"Starting", "Live"}
Request ==
    /\ serving /\ requests < Max /\ requests' = requests + 1
    /\ queue' = IF Stoppable THEN queue + 1 ELSE queue
    /\ PrintT("VBROW:Request|" \o run \o "|" \o ToString(queue) \o "|"
              \o (IF run = "Unknown" THEN "RunNotFound" ELSE "Accepted") \o "|" \o ToString(queue'))
    /\ last' = "None" /\ wrote' = 0 /\ UNCHANGED <<run, journal, dropped, serving>>

(* The submission was queued before any cancel, so it runs first. *)
Start == /\ serving /\ run = "Starting" /\ run' = "Live"
         /\ last' = "None" /\ wrote' = 0 /\ UNCHANGED <<queue, journal, dropped, serving, requests>>
(* The engine completes the run by itself, then forgets it to bound memory. *)
Finish == /\ serving /\ run = "Live" /\ run' = "Retained" /\ journal' = journal + 1
          /\ last' = "None" /\ wrote' = 0 /\ UNCHANGED <<queue, dropped, serving, requests>>
Retire == /\ serving /\ run = "Retained" /\ run' = "Unknown"
          /\ last' = "None" /\ wrote' = 0 /\ UNCHANGED <<queue, journal, dropped, serving, requests>>

(* Sound: the command runs. Fault: the journal refuses it before writing.
   Budget: the denial of a gate no longer fits the run's journal budget, so only
   the failure of the run is written and the denial is reported as refused.
   Torn: a row lands, the command is refused and the run goes on. *)
Modes == {"Sound", "Fault", "Budget", "Torn"}
Deliver(mode) ==
    LET refusal == run = "Unknown" \/ mode \in {"Budget", "Torn"}
        failed == refusal \/ mode = "Fault"
        rows == IF run = "Live" /\ mode # "Fault" THEN 1 ELSE 0
        after == IF rows = 1 /\ mode # "Torn" THEN "Retained" ELSE run
        out == Settle(failed, refusal, journal, journal + rows, after = "Retained")
    IN /\ serving /\ queue > 0 /\ run # "Starting" /\ queue' = queue - 1
       /\ (mode # "Sound" => run = "Live")
       /\ journal' = journal + rows /\ wrote' = rows
       /\ run' = after
       /\ dropped' = IF out = "Refused" THEN dropped + 1 ELSE dropped
       /\ serving' = (out # "Stop") /\ last' = out
       /\ PrintT("VBROW:Deliver|" \o run \o "|" \o mode \o "|" \o out \o "|" \o run' \o "|" \o ToString(rows))
       /\ UNCHANGED requests

Next == Request \/ Start \/ Finish \/ Retire \/ (\E mode \in Modes : Deliver(mode)) \/ UNCHANGED vars
Spec == Init /\ [][Next]_vars /\ WF_vars(Start) /\ WF_vars(\E mode \in Modes : Deliver(mode))

TypeOK == /\ run \in {"Unknown", "Starting", "Live", "Retained"} /\ queue \in 0..Max /\ journal \in 0..1
          /\ dropped \in 0..Max /\ requests \in 0..Max /\ wrote \in 0..1
          /\ last \in {"None", "Applied", "Refused", "RunEnded", "Stop"}
DropWroteNothing == last = "Refused" => wrote = 0 /\ serving
(* A command that is not applied left the run as it was or ended it for good. *)
EndedMeansOver == last = "RunEnded" => run = "Retained" /\ wrote = 1 /\ serving
(* A stop always leaves a run that is still live: a finished run cannot stop the server. *)
OnlyALiveRunStops == ~serving => last = "Stop" /\ run = "Live"
FinishedRunsHaveARow == run = "Retained" => journal = 1
(* Requests for a run that is over or unknown never take a place in the queue. *)
DeadRunsAreNotQueued == [][(run \in {"Retained", "Unknown"}) => queue' <= queue]_vars
QueueDrains == (queue > 0) ~> (queue = 0 \/ ~serving)
====
