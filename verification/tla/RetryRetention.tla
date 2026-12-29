----------------------- MODULE RetryRetention -----------------------
EXTENDS Naturals
CONSTANT Sticky
VARIABLES phase, terminal, retries
vars == <<phase, terminal, retries>>

\* An older failed run of this workflow competes for one retained slot.
Init == /\ phase = "active" /\ terminal = FALSE /\ retries = 0
Fail == /\ phase = "active" /\ phase' = "failed"
        /\ terminal' = TRUE /\ UNCHANGED retries
Checkpoint == /\ phase = "failed" /\ phase' = "checkpoint"
              /\ UNCHANGED <<terminal, retries>>
Retry == /\ phase \in {"failed", "checkpoint"} /\ retries < 2
         /\ phase' = "active" /\ retries' = retries + 1
         /\ terminal' = IF Sticky THEN terminal ELSE FALSE
Finish == /\ phase = "active" /\ phase' = "finished"
          /\ terminal' = TRUE /\ UNCHANGED retries
Next == Fail \/ Checkpoint \/ Retry \/ Finish \/ UNCHANGED vars
Retained == IF terminal THEN "newer" ELSE "older"
CorrectSlot == Retained = (IF phase = "active" THEN "older" ELSE "newer")
====================================================================
