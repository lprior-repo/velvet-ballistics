---- MODULE EmptyPage ----
EXTENDS Naturals, TLC, Sequences
\* Public collect_next at step 3, with or without recovered pagination state.
VARIABLES seed, live, pc, charged, result
vars == <<seed, live, pc, charged, result>>
Init == /\ seed \in {"Absent", "Terminal", "Early"} /\ live = (seed # "Absent")
        /\ pc = 3 /\ charged = 0 /\ result = "Ready"
Advance == /\ result = "Ready" /\ UNCHANGED seed
           /\ IF seed = "Early" THEN /\ result' = "Refused" /\ UNCHANGED <<live,pc,charged>>
                                ELSE /\ result' = "Done" /\ live' = FALSE /\ pc' = 4 /\ charged' = 1
           /\ PrintT("VBROW:" \o seed \o "|" \o result' \o "|" \o ToString(live') \o "|" \o ToString(pc') \o "|" \o ToString(charged'))
Next == Advance \/ (result # "Ready" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == /\ live \in BOOLEAN /\ pc \in 3..4 /\ charged \in 0..1 /\ result \in {"Ready","Refused","Done"}
Retire == result # "Ready" => <<result,live,pc,charged>> =
    (IF seed = "Early" THEN <<"Refused",TRUE,3,0>> ELSE <<"Done",FALSE,4,1>>)
====
