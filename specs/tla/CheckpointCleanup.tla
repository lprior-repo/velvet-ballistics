---- MODULE CheckpointCleanup ----
EXTENDS TLC
\* One request, one valid stored cut. Model a duplicate value reservation
\* with either a backed or an externally drained quota charge. No live run.
VARIABLES mode, fault, phase, valueHeld, charged, backed, selected, retry
vars == <<mode, fault, phase, valueHeld, charged, backed, selected, retry>>
Init == /\ mode \in {"Off", "On"}
        /\ fault \in {"None", "Stale", "Drained"}
        /\ phase = "Attempt"
        /\ valueHeld = (fault # "None")
        /\ charged = valueHeld
        /\ backed = (fault = "Stale")
        /\ selected = (mode = "On")
        /\ retry = FALSE

Attempt == /\ phase \in {"Attempt", "Full"}
           /\ phase' = IF valueHeld THEN "Forget" ELSE "Installed"
           /\ UNCHANGED <<valueHeld, charged, backed, selected, retry>>
Forget == /\ phase = "Forget"
          /\ valueHeld' = FALSE
          /\ phase' = "Release"
          /\ UNCHANGED <<charged, backed, selected, retry>>
Release == /\ phase = "Release"
           /\ charged' = (charged /\ ~backed)
           /\ backed' = FALSE
           /\ phase' = IF charged' THEN "CleanupFailed" ELSE "Clean"
           /\ UNCHANGED <<valueHeld, selected, retry>>
Decide == /\ phase = "Clean"
          /\ retry' = selected
          /\ selected' = FALSE
          /\ phase' = IF retry' THEN "Full" ELSE "Refused"
          /\ UNCHANGED <<valueHeld, charged, backed>>
Done == phase \in {"Installed", "Refused", "CleanupFailed"}
Next == /\ UNCHANGED <<mode, fault>>
        /\ (Attempt \/ Forget \/ Release \/ Decide \/ (Done /\ UNCHANGED vars))

CleanBeforeRetry == retry => (~valueHeld /\ ~charged /\ ~selected /\ mode = "On" /\ fault = "Stale")
FailureStops == (Done /\ fault = "Drained") =>
                (phase = "CleanupFailed" /\ charged /\ ~retry /\ selected = (mode = "On"))
Ending == Done => /\ ~valueHeld
                  /\ (retry = (mode = "On" /\ fault = "Stale"))
                  /\ (phase = "Installed" <=> (fault = "None" \/ retry))
                  /\ (phase = "Refused" <=> (mode = "Off" /\ fault = "Stale"))
                  /\ (charged = (fault = "Drained"))
Emit == Done => PrintT(<<"CLEANUP", mode, fault, phase, selected, retry>>)
====
