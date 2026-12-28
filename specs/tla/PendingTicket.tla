---- MODULE PendingTicket ----
EXTENDS Naturals, Sequences, TLC
\* Gate approval scans the journal before opening sequence 5. Tickets 1,2
\* denote (ticket, schedule sequence) pairs. Each edge is one row, including
\* rows ignored by the scan. Safety only: no fairness or progress assumption.
VARIABLES slot, prior, op, ticket, refused
vars == <<slot, prior, op, ticket, refused>>
Operations == {"Schedule", "Complete", "Abandon", "Fail", "EarlyFail",
               "LateSchedule", "LateComplete", "WrongRun", "WrongAction"}
Init == /\ slot = 0 /\ prior = 0 /\ op = "Init" /\ ticket = 0 /\ refused = FALSE
Scan(o,t) ==
    /\ prior' = slot /\ op' = o /\ ticket' = t
    /\ refused' = (o = "Schedule" /\ slot # 0)
    /\ slot' = CASE o = "Schedule" /\ slot = 0 -> t
                 [] o \in {"Complete", "Abandon", "Fail"} /\ t = slot -> 0
                 [] OTHER -> slot
    /\ PrintT("VBROW:" \o ToString(slot) \o "|" \o o \o "|" \o ToString(t)
              \o "|" \o ToString(slot') \o "|" \o IF refused' THEN "Refused" ELSE "Ok")
Next == \E o \in Operations, t \in 1..2 : Scan(o,t)
Spec == Init /\ [][Next]_vars
TypeOK == /\ slot \in 0..2 /\ prior \in 0..2 /\ ticket \in 0..2
          /\ op \in Operations \cup {"Init"} /\ refused \in BOOLEAN
SingleOwner == /\ refused = (prior > 0 /\ op = "Schedule")
               /\ (op = "Schedule" => slot = IF prior > 0 THEN prior ELSE ticket)
ExactSettlement == op # "Schedule" =>
    slot = IF prior = ticket /\ op \in {"Fail", "Abandon", "Complete"} THEN 0 ELSE prior
====
