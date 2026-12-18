---- MODULE TicketAuthority ----
EXTENDS Naturals, Sequences, TLC

VARIABLES present, request, decision
vars == <<present, request, decision>>
Inputs == [run : 0..3, attempt : 0..4, fence : 0..2,
           variation : {"Exact", "BadKey", "OtherStep", "WrongCapacity", "AbsentRun"}]
Init == /\ present \in BOOLEAN /\ request \in Inputs /\ decision = "Queued"
Outcome(q) == CASE q.variation = "AbsentRun" -> "RunNotFound"
                [] q.variation # "AbsentRun" /\ (~present \/ q.variation # "Exact") -> "Invalid"
                [] OTHER -> IF q.run = 2 /\ q.attempt = 3
                            THEN IF q.fence = 1 THEN "StaleFence" ELSE "Owned"
                            ELSE IF q.run = 1 /\ q.attempt = 3 THEN "StaleRun"
                            ELSE IF q.attempt \in 1..2 THEN "StaleAction"
                            ELSE "Invalid"
Check == /\ decision = "Queued" /\ decision' = Outcome(request)
         /\ UNCHANGED <<present, request>>
         /\ PrintT("VBROW:" \o (IF present THEN "1" ELSE "0") \o "|" \o request.variation
                    \o "|" \o ToString(request.run) \o "|" \o ToString(request.attempt)
                    \o "|" \o ToString(request.fence) \o "|" \o decision')
Next == Check \/ (decision # "Queued" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Check)
Authorized == decision = "Owned" <=>
    /\ decision # "Queued" /\ present /\ request.variation = "Exact"
    /\ request.run = 2 /\ request.attempt = 3 /\ request.fence \in {0, 2}
NoRetargeting == [][UNCHANGED <<present, request>>]_vars
Answered == <> (decision # "Queued")
====
