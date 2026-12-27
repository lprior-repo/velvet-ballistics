---- MODULE LoopLimits ----
EXTENDS Naturals, Sequences, TLC

\* A loop of `passes` passes with one action. The limits in its admission record were written
\* by this release, by an older one that counted the action once, or by neither.
CONSTANTS MaxPasses, Attempts

VARIABLES passes, record, issued, status
vars == <<passes, record, issued, status>>

Plan == [tickets |-> passes, cost |-> passes * Attempts]
Once == [tickets |-> 1, cost |-> Attempts]
Limit == IF record = Once THEN Plan ELSE record

Init == /\ passes \in 1..MaxPasses
        /\ record \in [tickets : 0..MaxPasses, cost : 0..(MaxPasses * Attempts)]
        /\ issued = 0 /\ status = "Running"

Row(result) == PrintT("VBROW:" \o ToString(passes) \o "|" \o ToString(record.tickets) \o "|"
                      \o ToString(record.cost) \o "|" \o ToString(issued) \o "|" \o result)

Issue == /\ status = "Running" /\ issued < passes
         /\ issued + 1 <= Limit.tickets /\ issued + 1 <= Limit.cost
         /\ issued' = issued + 1
         /\ UNCHANGED <<passes, record, status>>
Stop == /\ status = "Running" /\ issued < passes
        /\ (issued + 1 > Limit.tickets \/ issued + 1 > Limit.cost)
        /\ status' = "Stopped" /\ Row("Stopped")
        /\ UNCHANGED <<passes, record, issued>>
Finish == /\ status = "Running" /\ issued = passes
          /\ status' = "Finished" /\ Row("Finished")
          /\ UNCHANGED <<passes, record, issued>>
Over == status # "Running" /\ UNCHANGED vars
Next == Issue \/ Stop \/ Finish \/ Over
Spec == Init /\ [][Next]_vars /\ WF_vars(Issue \/ Stop \/ Finish)

TypeOK == /\ passes \in 1..MaxPasses /\ issued \in 0..MaxPasses
          /\ record.tickets \in 0..MaxPasses /\ record.cost \in 0..(MaxPasses * Attempts)
          /\ status \in {"Running", "Stopped", "Finished"}
\* A record with room for every pass, or with one ticket and all its attempts, is healthy.
Healthy == \/ record.tickets >= passes /\ record.cost >= passes
           \/ record.tickets = 1 /\ record.cost = Attempts
HealthyRunsAreNotStopped == Healthy => status # "Stopped"
\* A record that no release wrote holds to the letter.
ForeignRecordsBind ==
    (record.tickets # 1 \/ record.cost # Attempts)
        => (issued <= record.tickets /\ issued <= record.cost)
OneTicketPerPass == issued <= passes /\ (status = "Finished" => issued = passes)
Ends == <>(status # "Running")
====
