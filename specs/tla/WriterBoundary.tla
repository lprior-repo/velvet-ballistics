---- MODULE WriterBoundary ----
EXTENDS Naturals, Sequences, TLC
\* Single slot. Start one generation below MAX. Only a vacant slot may
\* attempt the overflowing issue. A refused close consumes the handle.
VARIABLES handle, slot, sealed, log, reply
vars == <<handle, slot, sealed, log, reply>>
Init == /\ handle = FALSE /\ slot = "stale" /\ sealed = FALSE
        /\ log = <<>> /\ reply = "-"
RECURSIVE Text(_)
Text(xs) == IF Len(xs) = 1 THEN Head(xs) ELSE Head(xs) \o "," \o Text(Tail(xs))
Emit(op) == /\ log' = Append(log, op)
            /\ PrintT("VBROW:" \o Text(log') \o "|" \o reply' \o "|"
                      \o (IF sealed' THEN "exhausted" ELSE slot'))
Take == /\ log = <<>> /\ handle' = TRUE /\ slot' = "ok"
        /\ UNCHANGED sealed /\ reply' = "max" /\ Emit("take")
Mark(reason) == /\ handle /\ Len(log) <= 2
                /\ slot' = (IF slot = "ok" THEN reason ELSE slot)
                /\ UNCHANGED <<handle, sealed>> /\ reply' = slot' /\ Emit(reason)
Close(op) == /\ handle /\ handle' = FALSE /\ UNCHANGED sealed
             /\ LET blocked == op \in {"heldFree", "heldDrop"} IN
                /\ slot' = (IF blocked \/ slot # "ok" THEN slot ELSE "stale")
                /\ reply' = (IF op \in {"drop", "heldDrop"} THEN "-"
                             ELSE IF blocked THEN "contended" ELSE slot)
             /\ Emit(op)
Probe(op) == /\ ~handle /\ Len(log) > 0
             /\ (log[Len(log)] \notin {"same", "other", "resize"} \/ (sealed /\ op = "resize" /\ log[Len(log)] # "resize"))
             /\ UNCHANGED <<handle, slot>>
             /\ sealed' = (sealed \/ (slot = "stale" /\ op # "resize"))
             /\ reply' = (IF sealed' THEN "exhausted" ELSE IF op = "resize" THEN "mismatch"
                          ELSE IF op = "other" THEN "full" ELSE IF slot = "ok" THEN "busy" ELSE slot)
             /\ Emit(op)
Next == Take \/ (\E r \in {"commit", "owner"}: Mark(r))
        \/ (\E op \in {"free", "drop", "heldFree", "heldDrop"}: Close(op))
        \/ (\E op \in {"same", "other", "resize"}: Probe(op))
Spec == Init /\ [][Next]_vars
FirstFault == Len(log) >= 2 /\ log[2] \in {"commit", "owner"} => slot = log[2]
Retained == ("heldFree" \in {log[i]: i \in DOMAIN log} \/ "heldDrop" \in {log[i]: i \in DOMAIN log}) => slot # "stale"
Closed == sealed => slot = "stale" /\ reply = "exhausted"
====
