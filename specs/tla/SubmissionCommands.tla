---- MODULE SubmissionCommands ----
EXTENDS Naturals, Sequences, TLC

Commands == {"Submit", "Lifetime", "PrePersisted", "Tenant", "Inputs", "Contracts",
             "InputsContracts", "TenantInputsContracts"}
VARIABLES command, strict, pc, queued, live, charges, journal, trace
vars == <<command, strict, pc, queued, live, charges, journal, trace>>

Plan == IF strict THEN <<"Queue", "MissingArtifact">>
        ELSE <<"Queue", "QueueFull", "Commit", "QueueDuplicate", "Duplicate", "QueueOther", "AtCapacity">>
Tenant == command \in {"Tenant", "TenantInputsContracts"}
Header == (IF command = "PrePersisted" THEN "" ELSE "RunSubmitted,")
          \o "RunAdmission," \o (IF Tenant THEN "TenantAdmission," ELSE "") \o "RunBudgetOrigin"
Writes == Header \o ",StepStarted,SlotWritten,StepSucceeded"
Trace == "RunSubmitted,StepStarted,SlotWritten"

Init == /\ command \in Commands /\ strict \in BOOLEAN /\ pc = 1
        /\ queued = 0 /\ live = 0 /\ charges = 0 /\ journal = "-" /\ trace = "-"

State(q, l, c, j, t) == ToString(q) \o "|" \o ToString(l) \o "|" \o ToString(c) \o "|"
                          \o ToString(IF Tenant THEN c ELSE 0) \o "|" \o j \o "|" \o t
Advance ==
    /\ pc <= Len(Plan)
    /\ LET op == Plan[pc] IN
         /\ CASE op \in {"Queue", "QueueOther", "QueueDuplicate"} ->
                    /\ queued = 0 /\ queued' = IF op = "QueueOther" THEN 2 ELSE 1
                    /\ charges' = IF op = "QueueDuplicate" THEN charges ELSE charges + 1
                    /\ UNCHANGED <<live, journal, trace>>
              [] op = "QueueFull" ->
                    /\ queued # 0 /\ UNCHANGED <<queued, live, charges, journal, trace>>
              [] op = "Commit" ->
                    /\ queued = 1 /\ live = 0 /\ ~strict
                    /\ queued' = 0 /\ live' = 1 /\ journal' = Writes /\ trace' = Trace
                    /\ UNCHANGED charges
              [] op = "Duplicate" ->
                    /\ live = 1 /\ queued = 1 /\ queued' = 0
                    /\ UNCHANGED <<live, charges, journal, trace>>
              [] op \in {"MissingArtifact", "AtCapacity"} ->
                    /\ IF strict THEN queued = 1 ELSE queued = 2 /\ live = 1
                    /\ queued' = 0 /\ charges' = charges - 1
                    /\ UNCHANGED <<live, journal, trace>>
         /\ PrintT("VBROW:" \o command \o "|" \o (IF strict THEN "Strict" ELSE "Relaxed")
                   \o "|" \o ToString(pc) \o "|" \o op \o "|" \o State(queued',live',charges',journal',trace'))
    /\ pc' = pc + 1 /\ UNCHANGED <<command, strict>>

Done == pc > Len(Plan)
Next == Advance \/ (Done /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Advance)
TypeOK == /\ queued \in 0..2 /\ live \in 0..1 /\ charges \in 0..2 /\ pc \in 1..(Len(Plan)+1)
Accounting == charges = live + (IF queued # 0 /\ queued # live THEN 1 ELSE 0)
Publication == IF live = 0 THEN journal = "-" /\ trace = "-"
               ELSE ~strict /\ journal = Writes /\ trace = Trace
QueueDrains == <> (Done /\ queued = 0 /\ charges = live)
====
