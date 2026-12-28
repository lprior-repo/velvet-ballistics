---- MODULE AdmissionCleanup ----
EXTENDS Naturals, Sequences, TLC
\* Unit tenant charge, one journal cursor. A checked out run with no
\* aggregate reservation blocks a capacity change. The Drive/owned case
\* pairs this peer with refusal of the drive after the four-row volatile
\* admission prefix. A successful drive ends the run. Cursor is presence,
\* not its sequence number. State and Shutdown release only the charge.
VARIABLES owned, path, pc, cap, cost, cursor
vars == <<owned, path, pc, cap, cost, cursor>>
Init == /\ owned \in BOOLEAN /\ path \in {"Drive", "State", "Shutdown"}
        /\ (owned => path = "Drive")
        /\ pc = 0 /\ cap = 2 /\ cost = 0 /\ cursor = 1
Adjust == /\ pc = 0 /\ pc' = 1 /\ cap' = IF owned THEN cap ELSE 1
          /\ UNCHANGED <<cost, cursor>>
Reserve == /\ pc = 1 /\ pc' = 2 /\ cost' = 1 /\ UNCHANGED <<cap, cursor>>
\* Validated global limit cannot shrink below usage. The shard's tenant
\* limit stays one, so a second reservation by this tenant is refused.
Refuse == /\ pc = 2 /\ pc' = 3 /\ cost' = cost /\ UNCHANGED <<cap, cursor>>
Release == /\ pc = 3 /\ pc' = 4 /\ UNCHANGED cap
           /\ cost' = IF owned THEN cost ELSE 0
           /\ cursor' = IF path = "Drive" /\ ~owned THEN 0 ELSE cursor
F(x) == "|" \o ToString(x)
Next == \/ /\ (Adjust \/ Reserve \/ Refuse \/ Release) /\ UNCHANGED <<owned, path>>
           /\ PrintT("VBROW:" \o path \o F(owned) \o F(pc') \o F(cap') \o F(cost') \o F(cursor'))
        \/ (pc = 4 /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars
TypeOK == pc \in 0..4 /\ cap \in 1..2 /\ cost \in 0..2 /\ cursor \in 0..1
Capacity == cap = (IF owned \/ pc = 0 THEN 2 ELSE 1)
OneCharge == pc < 4 => cost = (IF pc >= 2 THEN 1 ELSE 0)
Returned == pc = 4 => cost = (IF owned THEN 1 ELSE 0)
CursorCustody == cursor = (IF path = "Drive" /\ pc = 4 /\ ~owned THEN 0 ELSE 1)
====
