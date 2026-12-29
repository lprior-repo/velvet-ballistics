---- MODULE StartupExpiration ----
EXTENDS Naturals, Sequences, TLC

\* A live step on the first run or after an operator retry. An action
\* retry changes its own counter only. Expiry is not a new retry grant.
VARIABLES run, action, phase, tail
vars == <<run, action, phase, tail>>
Init == /\ run \in 1..2 /\ action = 1 /\ phase = "live" /\ tail = <<>>
Retry == /\ phase = "live" /\ action < 3 /\ action' = action + 1
         /\ UNCHANGED <<run, phase, tail>>
Expire == /\ phase = "live" /\ phase' = "expired"
          /\ tail' = Append(tail, run)
          /\ UNCHANGED <<run, action>>
Restart == /\ phase = "expired" /\ phase' = "over"
           /\ UNCHANGED <<run, action, tail>>
Next == Retry \/ Expire \/ Restart \/ (phase = "over" /\ UNCHANGED vars)
CorrectEnding == tail = IF phase = "live" THEN <<>> ELSE <<run>>
Emit == phase # "over" \/ PrintT(ToString(run) \o "|" \o ToString(action) \o "|" \o ToString(tail[1]))
====
