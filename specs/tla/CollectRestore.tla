---- MODULE CollectRestore ----
EXTENDS Naturals, Sequences, TLC
\* One collector, one two-item page. Replay a snapshot or a journal prefix,
\* then duplicate, refuse a corrupt successor, or retire via output marker.
VARIABLES source, op, live, items, pages, result
vars == <<source, op, live, items, pages, result>>
Init == /\ source \in {"Extra", "Journal"} /\ op = "Seed"
        /\ live = FALSE /\ items = 0 /\ pages = 0 /\ result = "None"
Restore == /\ op = "Seed" /\ op' = "Restore" /\ live' = TRUE
           /\ items' = 2 /\ pages' = 1 /\ result' = "Ok"
Replay == /\ op = "Restore" /\ op' \in {"Duplicate", "WrongPage", "Empty", "Finish"}
          /\ live' = (op' # "Finish") /\ UNCHANGED <<items,pages>>
          /\ result' = IF op' \in {"Duplicate", "Finish"} THEN "Ok" ELSE "Rejected"
Step == /\ (Restore \/ Replay) /\ UNCHANGED source
        /\ PrintT("VBROW:" \o source \o "|" \o op' \o "|" \o ToString(live') \o "|" \o ToString(items')
                  \o "|" \o ToString(pages') \o "|" \o result')
Done == op \notin {"Seed", "Restore"}
Next == Step \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Step)
TypeOK == /\ live \in BOOLEAN /\ items \in 0..2 /\ pages \in 0..1
          /\ result \in {"None", "Ok", "Rejected"}
Retained == live = (op \notin {"Seed", "Finish"})
CountOnce == op # "Seed" => items = 2 /\ pages = 1
Refusal == (result = "Rejected") = (op \in {"WrongPage", "Empty"})
Progress == <>Done
====
