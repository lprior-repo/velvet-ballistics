---- MODULE PristineResume ----
EXTENDS TLC, Sequences
CONSTANT DropPrimary
VARIABLES binding, terminal, queued, shared, installed, phase, receipt, errors
vars == <<binding, terminal, queued, shared, installed, phase, receipt, errors>>
inputs == <<binding, terminal, queued, shared>>
Bit(b) == IF b THEN "1" ELSE "0"
Add(s, e) == IF s = "" \/ DropPrimary THEN e ELSE s \o "+" \o e
Init == /\ terminal \in BOOLEAN /\ queued \in BOOLEAN /\ shared \in BOOLEAN
        /\ binding \in {"plain", "present", "absent"}
        /\ binding # "plain" => ~(terminal \/ queued \/ shared)
        /\ phase = IF binding = "plain" THEN "inspect" ELSE "install"
        /\ installed = FALSE
        /\ receipt = FALSE /\ errors = ""
Install == /\ phase = "install" /\ phase' = "inspect"
           /\ installed' = (binding = "present")
           /\ UNCHANGED <<receipt, errors>>
Missing == binding # "plain" /\ ~installed
Inspect == /\ phase = "inspect"
           /\ phase' = IF terminal \/ Missing THEN "shutdown" ELSE "activate"
           /\ errors' = IF terminal THEN "reject" ELSE IF Missing THEN "secret" ELSE ""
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
        /\ (Install \/ (UNCHANGED installed /\ (Inspect \/ Activate \/ Observe \/ Shutdown \/ Release))
            \/ (phase = "done" /\ UNCHANGED vars))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
NoRedrive == terminal => (~receipt /\ phase \notin {"activate", "tick"})
KeepPrimary == terminal /\ phase # "inspect" => errors \in {"reject", "reject+queue", "reject+owner", "reject+queue+owner"}
Finish == <>(phase = "done")
SecretGate == /\ phase # "install" => (installed = (binding = "present"))
              /\ binding = "absent" => (~receipt /\ phase \notin {"activate", "tick"})
              /\ binding = "present" /\ phase = "done" => (receipt /\ errors = "")
Label == IF binding = "plain" THEN Bit(terminal) \o Bit(queued) \o Bit(shared)
         ELSE "secret" \o Bit(binding = "present")
Rows == phase = "done" => PrintT("VBROW:" \o Label
                                \o "|" \o Bit(receipt) \o "|" \o errors)
====
