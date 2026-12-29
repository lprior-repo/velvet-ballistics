---- MODULE TerminalCheckpointBatch ----
EXTENDS TLC, Sequences
\* A strict batch starts after a durable prefix. Both retained cuts belong
\* to the target run. A neighboring run has a separate checkpoint.
Terminal == {"Finish", "Fail", "Cancel", "Kill"}
VARIABLES event, cut, phase, erase, appended, retained, peer
vars == <<event, cut, phase, erase, appended, retained, peer>>
Init == /\ event \in Terminal \cup {"Wait"}
        /\ cut \in {"Commit", "Drop", "Reject"}
        /\ phase = "Prefix" /\ erase = FALSE /\ appended = FALSE
        /\ retained = TRUE /\ peer = TRUE
Stage == /\ phase = "Prefix" /\ phase' = "Staged"
         /\ erase' = (event \in Terminal)
         /\ UNCHANGED <<appended, retained, peer>>
\* Reject: appending a duplicate prefix key poisons the staged batch.
Resolve == /\ phase = "Staged" /\ phase' = "Resolved"
           /\ appended' = (cut = "Commit")
           /\ retained' = IF appended' /\ erase THEN FALSE ELSE retained
           /\ erase' = FALSE /\ UNCHANGED peer
Reopen == /\ phase = "Resolved" /\ phase' = "Reopened"
          /\ UNCHANGED <<erase, appended, retained, peer>>
Bit(b) == IF b THEN "1" ELSE "0"
Next == /\ UNCHANGED <<event, cut>>
        /\ ((Stage \/ Resolve \/ Reopen)
            /\ PrintT("VBROW:" \o event \o "|" \o cut \o "|" \o phase'
                      \o "|" \o Bit(appended') \o "|" \o Bit(retained') \o "|" \o Bit(peer')))
            \/ (phase = "Reopened" /\ UNCHANGED vars)
Atomic == /\ peer /\ (retained <=> (~appended \/ event = "Wait"))
          /\ (appended <=> (phase \in {"Resolved", "Reopened"} /\ cut = "Commit"))
====
