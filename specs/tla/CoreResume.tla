---- MODULE CoreResume ----
EXTENDS Naturals, TLC, Sequences
\* One suspended Do, continuation Finish, no handler. The event is returned, not persisted.
VARIABLES op, mark, pc, charged, value, event
vars == <<op, mark, pc, charged, value, event>>
Init == /\ op = "Pending" /\ mark = "Running" /\ pc = 0
        /\ charged = 0 /\ value = 0 /\ event = "None"
Resolve == /\ op = "Pending" /\ op' \in {"Complete", "Fail", "BadLength"}
           /\ CASE op' = "Complete" -> /\ mark' = "Succeeded" /\ event' = "Completed"
                                       /\ pc' = 1 /\ charged' = 1 /\ value' = 99
                [] op' = "Fail" -> /\ mark' = "Failed" /\ event' = "Failed"
                                   /\ UNCHANGED <<pc, charged, value>>
                [] OTHER -> UNCHANGED <<mark, pc, charged, value, event>>
           /\ PrintT("VBROW:" \o op' \o "|" \o mark' \o "|" \o ToString(pc') \o "|" \o ToString(charged')
                     \o "|" \o ToString(value') \o "|" \o event')
Next == Resolve \/ (op # "Pending" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == /\ pc \in 0..1 /\ charged \in 0..1 /\ value \in {0,99}
          /\ mark \in {"Running","Succeeded","Failed"} /\ event \in {"None","Completed","Failed"}
Publication == <<pc,charged,value>> = (IF op = "Complete" THEN <<1,1,99>> ELSE <<0,0,0>>)
Journal == <<mark,event>> = CASE op = "Complete" -> <<"Succeeded","Completed">>
                               [] op = "Fail" -> <<"Failed","Failed">>
                               [] OTHER -> <<"Running","None">>
====
