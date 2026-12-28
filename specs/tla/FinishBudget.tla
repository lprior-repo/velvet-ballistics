---- MODULE FinishBudget ----
EXTENDS Naturals, TLC, Sequences
\* One empty-evidence finish, one byte already charged. Cost is normalized
\* to one encoded row. Replay substitutes the row's actual postcard size.
VARIABLES limit, done, rows, ended
vars == <<limit, done, rows, ended>>
Init == /\ limit \in 1..3 /\ done = FALSE /\ rows = 0 /\ ended = FALSE
Finish == /\ ~done /\ done' = TRUE /\ UNCHANGED limit
          /\ rows' = IF 1 + 1 <= limit THEN 1 ELSE 0
          /\ ended' = (rows' = 1)
          /\ PrintT("VBROW:" \o ToString(limit) \o "|" \o ToString(rows') \o "|" \o ToString(ended'))
Next == Finish \/ (done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == limit \in 1..3 /\ done \in BOOLEAN /\ rows \in 0..1 /\ ended \in BOOLEAN
ExactFit == done => rows = (IF limit > 1 THEN 1 ELSE 0)
Published == ended = (rows = 1)
====
