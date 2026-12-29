------------------------ MODULE ConcurrentLaneScope ------------------------
EXTENDS Naturals, Sequences, TLC
VARIABLES parent, grant, fault, phase, active, saved, pc, left, result
vars == <<parent,grant,fault,phase,active,saved,pc,left,result>>

\* Model one call of run_lane. The enclosing start has already spent its
\* step. Owner 0 is a real step (not None); 7 represents an outer caller.
Init == /\ parent \in {"none","7"} /\ grant \in 0..2 /\ fault \in 0..1
        /\ phase = "call" /\ active = parent /\ saved = "none"
        /\ pc = 0 /\ left = grant /\ result = "pending"
Enter == /\ phase = "call" /\ saved' = active /\ active' = "0"
         /\ phase' = "lane" /\ pc' = 1 /\ UNCHANGED <<left,result>>
         /\ PrintT("VBROW:Enter|" \o parent \o "|" \o saved' \o "|" \o active')
Cut == /\ phase = "lane" /\ left = 0 /\ UNCHANGED <<pc,left,active,saved>>
       /\ result' = "cut" /\ phase' = "return"
Body == /\ phase = "lane" /\ pc = 1 /\ left > 0 /\ left' = left - 1
        /\ UNCHANGED <<active,saved>>
        /\ IF fault = 1 THEN /\ result' = "error" /\ phase' = "return" /\ pc' = pc
                         ELSE /\ result' = result /\ phase' = phase /\ pc' = 2
LaneEnd == /\ phase = "lane" /\ pc = 2 /\ left > 0 /\ active = "0"
           /\ left' = left - 1 /\ pc' = 5 /\ result' = "value"
           /\ phase' = "return" /\ UNCHANGED <<active,saved>>
Restore == /\ phase = "return" /\ phase' = "done" /\ active' = saved
           /\ UNCHANGED <<pc,left,saved,result>>
           /\ PrintT("VBROW:Restore|" \o parent \o "|" \o ToString(grant) \o "|"
              \o ToString(fault) \o "|" \o result \o "|" \o ToString(pc) \o "|"
              \o ToString(left) \o "|" \o active')
Next == /\ UNCHANGED <<parent,grant,fault>>
        /\ (Enter \/ Body \/ Cut \/ LaneEnd \/ Restore \/ (phase = "done" /\ UNCHANGED vars))
Spec == Init /\ [][Next]_vars /\ WF_vars(Next)
Scoped == phase \in {"lane","return"} => active = "0" /\ saved = parent
Balanced == phase = "done" => active = parent
Outcome == phase = "done" =>
    CASE grant = 0 -> result = "cut" /\ pc = 1 /\ left = 0
      [] fault = 1 -> result = "error" /\ pc = 1 /\ left = grant-1
      [] grant = 1 -> result = "cut" /\ pc = 2 /\ left = 0
      [] OTHER -> result = "value" /\ pc = 5 /\ left = 0
Progress == <>(phase = "done")
=============================================================================
