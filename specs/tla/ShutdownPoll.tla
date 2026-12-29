---- MODULE ShutdownPoll ----
EXTENDS Naturals, Sequences, TLC
(* A blocked Shutdown reply, one bystander, and a finite idle deadline.
   The environment eventually makes the writer writable, disconnects, or
   reaches its deadline. Immediate means another turn without sleeping. *)
VARIABLES ending, phase, held, pending, immediate, alive, delivered
vars == <<ending, phase, held, pending, immediate, alive, delivered>>
Init == /\ ending \in {"Drain", "Disconnect", "Deadline"} /\ phase = 0
        /\ held = 2 /\ pending = 0 /\ immediate = 1 /\ alive = 1 /\ delivered = 0
Row == PrintT("VBROW:" \o ending \o "|" \o ToString(phase') \o "|" \o ToString(held')
              \o "|" \o ToString(pending') \o "|" \o ToString(immediate') \o "|" \o ToString(alive') \o "|" \o ToString(delivered'))
Shutdown == /\ phase = 0 /\ phase' = 1 /\ held' = 1 /\ pending' = 1
            /\ UNCHANGED <<ending, immediate, alive, delivered>> /\ Row
WouldBlock == /\ phase \in 1..2 /\ phase' = phase + 1 /\ immediate' = 0
              /\ UNCHANGED <<ending, held, pending, alive, delivered>> /\ Row
Finish == /\ phase = 3 /\ phase' = 4 /\ held' = 0 /\ pending' = 0 /\ alive' = 0
          /\ delivered' = IF ending = "Drain" THEN 1 ELSE 0
          /\ UNCHANGED <<ending, immediate>> /\ Row
Step == Shutdown \/ WouldBlock \/ Finish
Next == Step \/ (phase = 4 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step)
OnlyReplies == phase > 0 => held = pending
NoSpin == phase >= 2 => immediate = 0
AckCustody == phase > 0 => (pending = alive /\ (alive = 1) = (phase < 4))
Receipt == (delivered = 1) = (phase = 4 /\ ending = "Drain")
Stops == <>(alive = 0)
====
