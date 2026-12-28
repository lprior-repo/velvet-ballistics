-------------------------- MODULE SlotEmission --------------------------
EXTENDS Naturals, TLC, Sequences
\* One drive emission before journal preparation. A = secret slot 2, B = slot 0.
\* Reduce observes output A then iterator A or B. Missing A records a gap
\* except on the error route, where the read error propagates. No fairness.
VARIABLES route, present, rows, gaps, failed
vars == <<route, present, rows, gaps, failed>>
Routes == {"error", "collect", "same", "distinct"}
Init == /\ route = "idle" /\ present = FALSE /\ rows = "" /\ gaps = 0 /\ failed = FALSE
Emit(r,ok) ==
    /\ route' = r /\ present' = ok
    /\ rows' = (IF ok THEN "A" ELSE "") \o (IF r = "distinct" THEN "B" ELSE "")
    /\ failed' = (~ok /\ r = "error")
    /\ gaps' = IF ok \/ failed' THEN 0 ELSE 1
    /\ PrintT("VBROW:" \o r \o "|" \o ToString(ok) \o "|" \o rows' \o "|"
              \o ToString(gaps') \o "|" \o ToString(failed'))
Next == IF route = "idle" THEN \E r \in Routes, ok \in BOOLEAN : Emit(r,ok)
        ELSE UNCHANGED vars
Spec == Init /\ [][Next]_vars
TypeOK == gaps \in 0..2 /\ failed \in BOOLEAN /\ route \in Routes \cup {"idle"}
DistinctWrites == rows = (IF route = "distinct" THEN (IF present THEN "AB" ELSE "B")
                          ELSE (IF present THEN "A" ELSE ""))
ReadOutcome == /\ failed = (route = "error" /\ ~present)
               /\ gaps = (IF route \in {"same", "distinct", "collect"} /\ ~present THEN 1 ELSE 0)
=============================================================================
