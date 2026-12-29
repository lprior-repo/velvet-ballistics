---- MODULE CheckpointServer ----
EXTENDS TLC, Naturals
\* Two live journals, one engine slot. First has an image; second may lack one.
\* Retry is eligible only after occupation falls. Each drain consumes one batch.
VARIABLES config, image, phase, policy, held, waiting, pending, first, second
vars == <<config, image, phase, policy, held, waiting, pending, first, second>>
Modes == {"default", "zeroOn", "on", "shadow", "tiny"}
Mode(c) == IF c \in {"default", "zeroOn"} THEN "off" ELSE c
Report(p, present) == CASE p = "off" -> "quiet"
                        [] ~present -> "missing"
                        [] p = "tiny" -> "large"
                        [] p = "shadow" -> "match"
                        [] OTHER -> "selected"
Init == /\ config \in Modes /\ image \in BOOLEAN
        /\ policy = Mode(config) /\ phase = 0 /\ held = FALSE /\ waiting = FALSE
        /\ pending = "quiet" /\ first = "quiet" /\ second = "quiet"
Scan == /\ phase = 0 /\ held' = TRUE /\ waiting' = TRUE
        /\ pending' = Report(policy, TRUE)
        /\ UNCHANGED <<policy, first, second>>
DrainStart == /\ phase = 1 /\ first' = pending /\ pending' = "quiet"
              /\ UNCHANGED <<policy, held, waiting, second>>
Blocked == /\ phase = 2 /\ held /\ waiting
           /\ UNCHANGED <<policy, held, waiting, pending, first, second>>
Finish == /\ phase = 3 /\ held' = FALSE
          /\ UNCHANGED <<policy, waiting, pending, first, second>>
Retry == /\ phase = 4 /\ ~held /\ waiting /\ held' = TRUE /\ waiting' = FALSE
         /\ pending' = Report(policy, image)
         /\ UNCHANGED <<policy, first, second>>
DrainRetry == /\ phase = 5 /\ second' = pending /\ pending' = "quiet"
              /\ UNCHANGED <<policy, first, held, waiting>>
\* A direct duplicate recovery is refused. Enabled policies still account for it.
Duplicate == /\ phase = 6 /\ held /\ ~waiting
             /\ pending' = IF policy = "off" THEN "quiet" ELSE "refused"
             /\ UNCHANGED <<policy, held, waiting, first, second>>
Next == \/ /\ phase' = phase + 1 /\ UNCHANGED <<config, image>>
           /\ (Scan \/ DrainStart \/ Blocked \/ Finish \/ Retry \/ DrainRetry \/ Duplicate)
        \/ /\ phase = 7 /\ UNCHANGED vars
Capacity == /\ held = (phase \in {1,2,3,5,6,7})
            /\ waiting = (phase \in {1,2,3,4})
Sticky == policy = Mode(config)
Drained == phase \notin {1,5,7} => pending = "quiet"
Expected(c, has) == CASE c \in {"default", "zeroOn"} -> "quiet"
                       [] ~has -> "missing"
                       [] c = "shadow" -> "match"
                       [] c = "on" -> "selected"
                       [] OTHER -> "large"
Outcomes == /\ (phase >= 2 => first = Expected(config, TRUE))
            /\ (phase >= 6 => second = Expected(config, image))
            /\ (phase = 7 => pending = (IF config \in {"default", "zeroOn"} THEN "quiet" ELSE "refused"))
Emit == phase = 7 => PrintT(<<"SERVERCP", config, image, first, second, pending>>)
====
