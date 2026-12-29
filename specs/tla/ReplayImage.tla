---- MODULE ReplayImage ----
EXTENDS Naturals, Sequences, TLC
\* Restore a stored pause, then try a new admission. This is downstream of
\* pause::may_store. One inconsistent field at a time, not an event generator.
VARIABLES kind, fault, stage, held, prefixClosed
vars == <<kind, fault, stage, held, prefixClosed>>
Kinds == {"Idle","Wait","Question","Event","Action","Retry"}
Tickets == {"Action","Retry"}
Shape == {"Run","States","Calls","Attempts","Slots","Capacity","Zero"}
Checkpoint == {"Taint","Outside","Lanes","EmptySecret"}
Site == {"Pc","Mark","Node"}
Binding == {"Owner","Identity","Input","Output"}
Cases(k) == {"Exact","Limit","Over"} \cup Shape \cup Checkpoint
            \cup (IF k = "Idle" THEN {} ELSE Site)
            \cup (IF k \in Tickets THEN Binding ELSE {})
Init == /\ kind \in Kinds /\ fault \in Cases(kind)
        /\ stage = "Stored" /\ held = "-" /\ prefixClosed = FALSE
Executed == CASE fault = "Limit" -> 3 [] fault = "Over" -> 4 [] OTHER -> 0
Fits == /\ Executed <= 3
        /\ fault \notin Shape
        /\ fault \notin Checkpoint
        /\ (kind = "Idle" \/ fault \notin Site)
        /\ (kind \notin Tickets \/ fault \notin Binding)
Restore == /\ stage = "Stored" /\ UNCHANGED <<kind,fault>>
           /\ stage' = IF Fits THEN "Restore" ELSE "Refuse"
           /\ held' = IF Fits THEN kind ELSE "-"
           /\ prefixClosed' = Fits
           /\ PrintT("VBROW:" \o kind \o "|" \o fault \o "|" \o stage')
Admission == /\ stage = "Restore" /\ UNCHANGED <<kind,fault,held,prefixClosed>>
             /\ stage' = IF prefixClosed THEN (IF kind = "Retry" THEN "Buffered" ELSE "Blocked") ELSE "Reopened"
EndOfRows == /\ stage = "Buffered" /\ UNCHANGED <<kind,fault,held,prefixClosed>>
             /\ stage' = "Blocked"
Next == Restore \/ Admission \/ EndOfRows \/ (stage \in {"Blocked","Refuse","Reopened"} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
RoundTrip == stage # "Stored" /\ fault \in {"Exact","Limit"} =>
             stage \in {"Restore","Buffered","Blocked"} /\ held = kind
FailClosed == stage # "Stored" /\ fault \notin {"Exact","Limit"} =>
              stage = "Refuse" /\ held = "-" /\ prefixClosed = FALSE
NoReadmission == stage # "Reopened"
====
