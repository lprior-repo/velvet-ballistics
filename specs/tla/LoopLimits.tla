---- MODULE LoopLimits ----
EXTENDS Naturals, Sequences, TLC

\* A loop of `passes` passes with one action. The limits in its admission record were written
\* by this release, by an older one that counted the action once, or by neither. No limit is
\* above Ceiling: a plan whose passes may issue more is cut there, and only a plan whose
\* actions pass it when each counts once is refused.
CONSTANTS MaxPasses, MaxCost, Attempts, Ceiling

VARIABLES passes, record, issued, status
vars == <<passes, record, issued, status>>

Cut(n) == IF n < Ceiling THEN n ELSE Ceiling
Once == [tickets |-> 1, cost |-> Attempts]
Plan == [tickets |-> Cut(passes), cost |-> Cut(passes * Attempts)]
Refused == Once.tickets > Ceiling \/ Once.cost > Ceiling
Limit == IF record = Once THEN Plan ELSE record

Init == /\ passes \in 1..MaxPasses
        /\ record \in [tickets : 0..MaxPasses, cost : 0..MaxCost]
        /\ issued = 0
        /\ status = IF Refused THEN "Refused" ELSE "Running"

Row(result) == PrintT("VBROW:" \o ToString(passes) \o "|" \o ToString(record.tickets) \o "|"
                      \o ToString(record.cost) \o "|" \o ToString(Limit.tickets) \o "|"
                      \o ToString(Limit.cost) \o "|" \o ToString(issued) \o "|" \o result)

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
          /\ record.tickets \in 0..MaxPasses /\ record.cost \in 0..MaxCost
          /\ status \in {"Running", "Stopped", "Finished", "Refused"}
\* What one release after the other wrote: one ticket and all its attempts, then room for
\* every pass or up to the ceiling. Such a run stops only behind as many calls as the ceiling.
OlderRecord == record.tickets = 1 /\ record.cost = Attempts
Healthy == \/ OlderRecord
           \/ record.tickets >= passes /\ record.cost >= passes
           \/ record.tickets >= Ceiling /\ record.cost >= Ceiling
HealthyRunsAreNotStopped == Healthy /\ status = "Stopped" => issued >= Ceiling
\* The passes of a loop refuse no plan: a stored one would strand its runs.
AcceptedPlansStayAccepted == Attempts <= Ceiling => status # "Refused"
\* A record that no release wrote holds to the letter.
ForeignRecordsBind == ~OlderRecord => issued <= record.tickets /\ issued <= record.cost
OlderRunsAreBounded == OlderRecord => issued <= Ceiling
OneTicketPerPass == issued <= passes /\ (status = "Finished" => issued = passes)
Ends == <>(status # "Running")
====
