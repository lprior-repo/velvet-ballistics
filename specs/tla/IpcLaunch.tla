--------------------------- MODULE IpcLaunch ---------------------------
EXTENDS Naturals, TLC
\* Two durable action pauses compete for one slot. Duplicate journal row
\* at recovery (1), first poll (2), or waiting retry (3); 0 is clean.
VARIABLES fault, step, exit, drains, first, second, waiting, oversized
vars == <<fault,step,exit,drains,first,second,waiting,oversized>>
Init == /\ fault \in 0..3 /\ step = 0 /\ exit = 0 /\ drains = 0
        /\ first = 0 /\ second = 0 /\ waiting = 0 /\ oversized = 0
Fail(d) == /\ exit' = 5 /\ drains' = d
           /\ UNCHANGED <<first,second,waiting,oversized>>
Recover == IF fault = 1 THEN Fail(0) ELSE
           /\ first' = 1 /\ waiting' = 1
           /\ UNCHANGED <<second,oversized,exit,drains>>
Poll == IF fault = 2 THEN Fail(1) ELSE
        /\ first' = IF step = 4 THEN 0 ELSE first
        /\ UNCHANGED <<second,waiting,oversized,exit,drains>>
\* A bounded maintenance burst with one-byte cap, disabled in scenario 3.
Maintain == /\ oversized' = IF fault = 3 THEN 0 ELSE first
            /\ UNCHANGED <<first,second,waiting,exit,drains>>
ResumeWaiting == IF waiting = 0 \/ first = 1 THEN
                    UNCHANGED <<first,second,waiting,oversized,exit,drains>>
                 ELSE IF fault = 3 THEN Fail(1) ELSE
                    /\ second' = 1 /\ waiting' = 0
                    /\ UNCHANGED <<first,oversized,exit,drains>>
Next == IF exit # 0 \/ step = 7 THEN UNCHANGED vars ELSE
        /\ step' = step + 1 /\ UNCHANGED fault
        /\ CASE step = 0 -> Recover [] step \in {1,4} -> Poll
             [] step = 2 -> Maintain [] OTHER -> ResumeWaiting
Capacity == first + second <= 1 /\ second + waiting <= 1
Drain == drains = (IF exit = 5 /\ step > 1 THEN 1 ELSE 0)
Progress == step # 7 \/ (second = 1 /\ waiting = 0)
Observe == step = 0 \/ PrintT(vars)
=============================================================================
