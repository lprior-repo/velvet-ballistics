---- MODULE HydrationSeed ----
EXTENDS Naturals, Sequences, TLC
\* Model only the application of a seed to a private frame, not admission.
\* Two steps, zero through two slots, first/last, one past and u16::MAX.
VARIABLES kind, source, wanted, index, after, verdict
vars == <<kind, source, wanted, index, after, verdict>>
Addresses == {0,1,2,65535}
Marks == {"Running", "Succeeded", "Failed", "Waiting", "Asking"}
Sources == Marks \cup {"Pending", "Skipped", "Cancelled"}
Payloads == {"Clean", "Secret", "Derived"}
Init == /\ \/ /\ kind = "Step" /\ source \in Sources
           \/ /\ kind = "Slot" /\ source \in {"0", "1", "2"}
           \/ /\ kind = "Pc" /\ source \in {"0", "1"}
        /\ wanted = "-" /\ index = 0 /\ after = "-" /\ verdict = "Init"
\* Suspensions first go through Running, unlike success and failure.
CanRun == source \in {"Pending", "Running", "Waiting", "Asking"}
CanMark(m) == IF m \in {"Succeeded", "Failed"}
              THEN source \in {"Pending", "Running", m} ELSE CanRun
Width == CASE source = "0" -> 0 [] source = "1" -> 1 [] OTHER -> 2
Step == /\ kind = "Step" /\ wanted' \in Marks
        /\ verdict' = IF index' < 2 /\ CanMark(wanted') THEN "Ok" ELSE "StepRefused"
        /\ after' = IF verdict' = "Ok" THEN wanted' ELSE source
Slot == /\ kind = "Slot" /\ wanted' \in Payloads
        /\ verdict' = IF index' < Width THEN "Ok" ELSE "SlotRefused"
        /\ after' = IF verdict' = "Ok" THEN wanted' ELSE "Unchanged"
Pc == /\ kind = "Pc" /\ wanted' = "Move"
      /\ verdict' = IF index' < 2 THEN "Ok" ELSE "PcRefused"
      /\ after' = IF verdict' = "Ok" THEN ToString(index') ELSE source
Apply == /\ verdict = "Init" /\ UNCHANGED <<kind, source>>
         /\ index' \in Addresses /\ (Step \/ Slot \/ Pc)
         /\ PrintT("VBROW:" \o kind \o "|" \o source \o "|" \o wanted' \o "|"
                   \o ToString(index') \o "|" \o after' \o "|" \o verdict')
Next == Apply \/ (verdict # "Init" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == /\ kind \in {"Step", "Slot", "Pc"} /\ index \in Addresses
          /\ verdict \in {"Init", "Ok", "StepRefused", "SlotRefused", "PcRefused"}
Allowed == CASE source \in {"Pending", "Running"} -> Marks
             [] source \in {"Waiting", "Asking"} -> {"Running", "Waiting", "Asking"}
             [] source \in {"Failed", "Succeeded"} -> {source}
             [] OTHER -> {}
StepRule == kind = "Step" /\ verdict # "Init" =>
    IF index \in {0,1} /\ wanted \in Allowed THEN <<verdict,after>> = <<"Ok",wanted>>
    ELSE <<verdict,after>> = <<"StepRefused",source>>
SlotRule == kind = "Slot" /\ verdict # "Init" =>
    IF <<source,index>> \in {<<"1",0>>, <<"2",0>>, <<"2",1>>}
    THEN <<verdict,after>> = <<"Ok",wanted>> ELSE <<verdict,after>> = <<"SlotRefused","Unchanged">>
PcRule == kind = "Pc" /\ verdict # "Init" =>
    IF index \in {0,1} THEN <<verdict,after>> = <<"Ok",ToString(index)>>
    ELSE <<verdict,after>> = <<"PcRefused",source>>
====
