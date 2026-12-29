---- MODULE PendingOutput ----
EXTENDS Naturals, Sequences, TLC

\* One pending schedule. Both slot indices are in range; only the binding
\* to the plan can be wrong. Authority and ABI are valid in every case.
VARIABLES phase, plan, ticket, recorded, journal, snapshot,
          product, observed, resume, installed
vars == <<phase, plan, ticket, recorded, journal, snapshot,
          product, observed, resume, installed>>

Row(t, s) == [ticket |-> t, output |-> s, authority |-> TRUE, abi |-> TRUE]
Empty == Row(0, 0)
Init == /\ phase = "Empty" /\ plan = 0 /\ ticket = 0 /\ recorded = 0
        /\ journal = Empty /\ snapshot = Empty /\ installed = 0
        /\ product = "None" /\ observed = 0 /\ resume = "Skipped"

Schedule ==
    /\ phase = "Empty" /\ phase' = "Scheduled"
    /\ plan' \in 1..2 /\ ticket' \in 1..2 /\ recorded' \in 1..2
    /\ journal' = Row(ticket', recorded')
    /\ installed' = ticket'
    /\ UNCHANGED <<snapshot, product, observed, resume>>

Reopen ==
    /\ phase = "Scheduled" /\ phase' = "Cold"
    /\ installed' = 0 /\ snapshot' = journal
    /\ UNCHANGED <<plan, ticket, recorded, journal, product, observed, resume>>

SlotMatches == journal.output = plan
Accepted == journal.authority /\ journal.abi /\ SlotMatches
Recover ==
    /\ phase = "Cold" /\ phase' = "Done"
    /\ product' = IF Accepted THEN "Resumable" ELSE "pending_actions"
    /\ observed' = IF Accepted THEN journal.ticket ELSE 0
    \* Only probe recover_and_resume on refusal. Success would install a run.
    /\ resume' = IF Accepted THEN "Skipped" ELSE "pending_actions"
    /\ journal' = journal /\ installed' = installed
    /\ UNCHANGED <<plan, ticket, recorded, snapshot>>
    /\ PrintT("VBROW:" \o (IF recorded = plan THEN "Valid" ELSE "WrongOutput")
              \o "|" \o (IF product' = "Resumable" THEN product' ELSE "Refused")
              \o "|" \o (IF journal' = snapshot /\ installed' = 0 THEN "Unchanged" ELSE "Changed"))

Next == Schedule \/ Reopen \/ Recover \/ (phase = "Done" /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars

TypeOK == /\ phase \in {"Empty", "Scheduled", "Cold", "Done"}
          /\ {plan, ticket, recorded, installed, observed} \subseteq 0..2
          /\ {journal, snapshot} \subseteq [ticket: 0..2, output: 0..2, authority: BOOLEAN, abi: BOOLEAN]
          /\ product \in {"None", "Resumable", "pending_actions"}
          /\ resume \in {"Skipped", "pending_actions"}
ColdSnapshot ==
    /\ (phase # "Empty" => 0 \notin {ticket, plan, recorded})
    /\ (phase = "Scheduled" => installed = ticket /\ journal = Row(ticket, recorded))
    /\ (phase \in {"Cold", "Done"} => snapshot = Row(ticket, recorded))
    /\ (phase = "Cold" => installed = 0 /\ journal = snapshot)
ExactProduct == phase = "Done" =>
    IF recorded = plan THEN product = "Resumable" /\ observed = ticket
    ELSE product = "pending_actions" /\ observed = 0
ResumeRefusal == phase = "Done" =>
    resume = IF recorded # plan THEN "pending_actions" ELSE "Skipped"
ReadOnly == phase = "Done" => journal = snapshot /\ installed = 0
====
