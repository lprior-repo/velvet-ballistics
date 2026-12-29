---- MODULE PristineResume ----
EXTENDS TLC, Sequences
CONSTANT DropPrimary
VARIABLES terminal, queued, shared, phase, receipt, errors
vars == <<terminal, queued, shared, phase, receipt, errors>>
inputs == <<terminal, queued, shared>>
Bit(b) == IF b THEN "1" ELSE "0"
Add(s, e) == IF s = "" \/ DropPrimary THEN e ELSE s \o "+" \o e
Init == /\ terminal \in BOOLEAN /\ queued \in BOOLEAN /\ shared \in BOOLEAN
        /\ phase = "inspect" /\ receipt = FALSE /\ errors = ""
Inspect == /\ phase = "inspect"
           /\ phase' = IF terminal THEN "shutdown" ELSE "activate"
           /\ errors' = IF terminal THEN "reject" ELSE ""
           /\ UNCHANGED receipt
Activate == /\ phase = "activate" /\ phase' = "tick"
            /\ UNCHANGED <<receipt, errors>>
Observe == /\ phase = "tick" /\ phase' = "shutdown"
           /\ receipt' = TRUE /\ UNCHANGED errors
Shutdown == /\ phase = "shutdown" /\ phase' = "release"
            /\ errors' = IF queued THEN Add(errors, "queue") ELSE errors
            /\ UNCHANGED receipt
Release == /\ phase = "release" /\ phase' = "done"
           /\ errors' = IF shared THEN Add(errors, "owner") ELSE errors
           /\ UNCHANGED receipt
Next == /\ UNCHANGED inputs
        /\ (Inspect \/ Activate \/ Observe \/ Shutdown \/ Release
            \/ (phase = "done" /\ UNCHANGED vars))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
NoRedrive == terminal => (~receipt /\ phase \notin {"activate", "tick"})
KeepPrimary == terminal /\ phase # "inspect" => errors \in {"reject", "reject+queue", "reject+owner", "reject+queue+owner"}
Finish == <>(phase = "done")
Rows == phase = "done" => PrintT("VBROW:" \o Bit(terminal) \o Bit(queued) \o Bit(shared)
                                \o "|" \o Bit(receipt) \o "|" \o errors)
====
