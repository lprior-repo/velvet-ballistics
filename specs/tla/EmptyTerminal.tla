---- MODULE EmptyTerminal ----
EXTENDS Sequences, TLC
\* Terminal helpers with no drive evidence, no retry admission and a
\* submitted row already stored. One more journal slot, or none.
VARIABLES cause, room, home, appended
vars == <<cause, room, home, appended>>
Init == /\ cause \in {"finish", "fail"} /\ room \in BOOLEAN
        /\ home = "out" /\ appended = "none"
Commit == /\ home = "out" /\ UNCHANGED <<cause, room>>
          /\ appended' = IF room THEN cause ELSE "none"
          /\ home' = IF room THEN "ended" ELSE "map"
          /\ PrintT("VBROW:" \o cause \o "|" \o (IF room THEN "accept" ELSE "full")
                    \o "|" \o appended' \o "|" \o home')
Next == Commit \/ (home # "out" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
DurableOutcome == home # "out" => IF room THEN appended = cause /\ home = "ended"
                                   ELSE appended = "none" /\ home = "map"
====
