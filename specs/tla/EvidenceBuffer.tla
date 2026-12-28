-------------------------- MODULE EvidenceBuffer --------------------------
EXTENDS Naturals, Sequences, TLC
\* Refine TickRowBudget's aggregate count before journal preparation.
\* S=start, F=failure, O=success, T=tainted slot, X=collect slot, D=drain.
\* Capacity two exposes order, duplicates and overflow. No fairness assumed.
VARIABLES rows, prior, op, batch, refused
vars == <<rows, prior, op, batch, refused>>
Kinds == {"S", "F", "O", "T", "X"}
Init == /\ rows = "" /\ prior = "" /\ op = "D" /\ batch = "" /\ refused = FALSE
Push(k) == /\ op' = k /\ batch' = ""
           /\ refused' = (Len(rows) = 2)
           /\ rows' = IF refused' THEN rows ELSE rows \o k
Drain == /\ op' = "D" /\ batch' = rows /\ rows' = "" /\ refused' = FALSE
BufferStep == /\ prior' = rows
        /\ (Drain \/ \E k \in Kinds : Push(k))
        /\ PrintT("VBROW:" \o prior' \o "|" \o op' \o "|" \o rows' \o "|"
                  \o batch' \o "|" \o ToString(refused'))
Next == BufferStep
Spec == Init /\ [][Next]_vars
TypeOK == op \in Kinds \cup {"D"} /\ refused \in BOOLEAN /\ Len(rows) <= 2
Ordered == op # "D" /\ Len(prior) < 2 => ~refused /\ rows = prior \o op /\ batch = ""
FullIntact == op # "D" /\ Len(prior) = 2 => refused /\ rows = prior /\ batch = ""
TakenOnce == op = "D" => batch = prior /\ rows = "" /\ ~refused
=============================================================================
