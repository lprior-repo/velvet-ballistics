---- MODULE ResumeAfterCancel ----
\* A run that was cancelled stays cancelled: a resume request is refused and writes nothing.
EXTENDS Naturals

VARIABLES state, cancelled

vars == <<state, cancelled>>

States == {"Active", "Cancelled", "Completed"}

Init == /\ state = "Active"
        /\ cancelled = FALSE

Cancel == /\ state = "Active"
          /\ state' = "Cancelled"
          /\ cancelled' = TRUE

Finish == /\ state = "Active"
          /\ state' = "Completed"
          /\ UNCHANGED cancelled

\* Refused: the state and the journal stay as they were.
Resume == /\ state = "Cancelled"
          /\ UNCHANGED vars

Next == Cancel \/ Finish \/ Resume

Spec == Init /\ [][Next]_vars

TypeOK == /\ state \in States
          /\ cancelled \in BOOLEAN

\* Once a cancellation is recorded, the run is never active or completed again.
CancelledStaysCancelled == cancelled => state = "Cancelled"

\* A run that was never cancelled can only move forward from Active.
ActiveOnlyForward == [][state = "Completed" => state' = "Completed"]_vars

====
